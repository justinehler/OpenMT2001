//! Building management presentation. Quotes and admission come from the live worker.
use crate::{
    business_operations::Inspection,
    ui::{self, Surface},
};
use openmt2001::content_path::ContentPath as _;
use openmt2001::{
    archive::ArchiveIndex,
    mesh::CachedMesh,
    pe::PeImage,
    render::{PreparedScene, Renderer},
    texture::TextureSet,
};
use std::{fs, path::Path, sync::mpsc};

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub action: [f32; 4],
    pub description: [f32; 4],
    pub quote: [f32; 4],
    pub list_top: f32,
}
impl Layout {
    /// Original408da0, with432ff0/433010 dimensions already in640-pixel coordinates.
    pub fn new([l, t, r, _b]: [f32; 4], [w, h]: [u32; 2]) -> Self {
        let x = l + ((f64::from(r) - f64::from(l)) * 0.5 - f64::from(w / 2)).trunc() as f32;
        Self {
            action: [x, t + 70., x + w as f32, t + 70. + h as f32],
            description: [l + 4., t + 5., r - 4., t + 45.],
            quote: [l + 4., t + 40., r - 4., t + 55.],
            list_top: (f64::from(t + 40.) + f64::from(t) + 40.).trunc() as f32,
        }
    }
}
pub struct Assets {
    base: Vec<Surface>,
    title_backgrounds: Vec<Surface>,
    textures: Vec<Surface>,
    action_buttons: [[Surface; 4]; 3],
    detail_arrows: [[Surface; 6]; 3],
    display: [u32; 2],
    fonts: [Vec<Surface>; 3],
    tabs: [Vec<u8>; 3],
    title_fonts: Vec<Surface>,
    title_tab: Vec<u8>,
    strings: Vec<Vec<u8>>,
    modes: [[f32; 4]; 6],
    bounds: [f32; 4],
    title_text_bounds: [f32; 4],
    pub layout: Layout,
    detail_buttons: [[f32; 4]; 2],
    information: ui::MppModes,
    color: u32,
    palette: Vec<u32>,
    report_line_height: i32,
}
fn hit([l, t, r, b]: [f32; 4], [x, y]: [f32; 2]) -> bool {
    x >= l && x <= r && y >= t && y <= b
}
fn quad(s: &mut Surface, [l, t, r, b]: [f32; 4], color: u32) {
    s.quad(
        [[l, t], [l, b], [r, b], [r, t]],
        [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
        [color; 4],
    );
}
// 41e6b1 selects font3 (our batch0); 408b50 selects the heading's
// language entry, then 440ad0 assigns palette16 to its glyphs.
fn information_heading_style(info: usize) -> (usize, usize, usize) {
    (0, 16, [30, 1405][info])
}
fn report_number_glyphs(value: f64) -> Result<Vec<u8>, String> {
    // 407010 supplies Landscape values to 441480's %f token, whose
    // internal format is %.2f (535894), shared with Voting Results.
    Ok(ui::decimal2(value as f32)?
        .bytes()
        .map(|b| b - 32)
        .collect())
}
struct ConversionTextRow {
    name: Vec<u8>,
    price: Vec<u8>,
    final_price_line: bool,
    // 4319e0 enables only the first physical row of each appended name.
    candidate: Option<usize>,
}

fn detail_button_bounds([l, t, r, _]: [f32; 4], [w, h]: [u32; 2]) -> [[f32; 4]; 2] {
    let half = (w / 2) as f32;
    let (w, h) = (w as f32, h as f32);
    let y = t + 140.;
    let left = l + w + half;
    let right = r - w - w - half;
    [[left, y, left + w, y + h], [right, y, right + w, y + h]]
}

// 441770 wraps the input before 4406a0 assigns native-size row origins.
fn list_text_lines(tab: &[u8], text: &[u8], width: f32) -> Result<Vec<Vec<u8>>, String> {
    let (offsets, bytes) =
        openmt2001::prompt_queue::wrap_with_gap(tab, text, width.trunc() as i32, -1)?;
    let mut lines = offsets
        .windows(2)
        .map(|range| {
            let end = range[1].saturating_sub(1).min(bytes.len());
            bytes[range[0].min(end)..end].to_vec()
        })
        .collect::<Vec<_>>();
    if lines.is_empty() {
        lines.push(Vec::new());
    }
    Ok(lines)
}
fn paint_list_line(
    pages: &mut [Surface],
    tab: &[u8],
    text: &[u8],
    origin: [f32; 2],
    color: u32,
) -> Result<(), String> {
    use openmt2001::font::{Font, Layout};
    for glyph in Font::parse(tab)?.layout(
        text,
        Layout {
            origin,
            depth: 0.5,
            scale: 1.,
            gap: -1,
            baseline: 0,
        },
    )? {
        pages[glyph.page].quad(glyph.positions.map(|p| [p[0], p[1]]), glyph.uv, [color; 4]);
    }
    Ok(())
}

impl Assets {
    pub fn apply_board(
        &mut self,
        board: &openmt2001::packed_language::PackedLanguage,
    ) -> Result<(), String> {
        crate::board_selection::overlay(&mut self.strings, board)
    }

    pub fn load(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        strings: &[&[u8]],
        exe: &[u8],
    ) -> Result<Self, String> {
        let image = PeImage::parse(exe)?;
        Self::load_with_image(index, archive, installer, strings, &image)
    }

    pub fn load_with_image(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        strings: &[&[u8]],
        image: &PeImage<'_>,
    ) -> Result<Self, String> {
        let payload = |n: &str| -> Result<&[u8], String> {
            let e = index
                .find(n)
                .ok_or_else(|| format!("Missing building panel asset {n}"))?;
            archive
                .get(e.offset as usize..(e.offset + e.length) as usize)
                .ok_or("Building asset bounds".into())
        };
        let name = "gamedata2/brand_new_panels/main_panel_v2.tm";
        let (base, _) = ui::panel_frame_base(index, archive, name, &(0..9).collect::<Vec<_>>(), 9)?;
        let mesh = CachedMesh::parse(payload(name)?)?;
        // 4087c2 uses neutral owner gray when the building has no owner.
        let mut title_backgrounds = vec![ui::mpp_background_title(
            &mesh,
            9,
            image,
            Some([0xff808080, 0xff808080, 0x55808080, 0x55808080]),
        )?];
        for character in 0..10 {
            // 408750 reads the owner's character palette, then 41f080 sets
            // the title's opaque-left and one-third-alpha-right colors.
            let color = image
                .game_data()?
                .get(openmt2001::game_data::presentation::OWNER_COLORS)
                .map_err(|e| e.to_string())?
                .primary[character];
            let faded = (color & 0x00ff_ffff) | (((color >> 24) / 3) << 24);
            title_backgrounds.push(ui::mpp_background_title(
                &mesh,
                9,
                image,
                Some([color, color, faded, faded]),
            )?);
        }
        let regions = openmt2001::ui_mesh::regions(&mesh, 9)?;
        let region = |n: &str| -> Result<[f32; 4], String> {
            regions
                .iter()
                .find(|r| r.name == n)
                .map(|r| r.bounds)
                .ok_or_else(|| format!("Building panel region {n}"))
        };
        let modes = [
            region("P_MAIN_ICON2")?,
            region("P_MAIN_ICON3")?,
            region("P_MAIN_ICON4")?,
            region("P_MAIN_ICON5")?,
            region("P_MAIN_ICON6")?,
            region("P_MAIN_OVERLAY_TOGGLE2")?,
        ];
        let mut title_text_bounds = region("P_MAIN_TITLE_AREA1")?;
        title_text_bounds[0] += 10.;
        title_text_bounds[2] += 10.;
        title_text_bounds[3] = region("P_MAIN_TITLE_AREA2")?[3];
        let bounds = region("P_MAIN_MAIN_WINDOW")?;
        let textures = TextureSet::parse(payload("gamedata2/GenericTextures640/textures.gtd")?)
            .map_err(|e| e.to_string())?
            .textures
            .iter()
            .map(Surface::from_cached_texture)
            .collect::<Vec<_>>();
        let mut action_buttons = vec![[76, 77, 78, 143].map(|i| textures[i].clone())];
        let arrow_images = openmt2001::gameplay_values::panels::BUSINESS_DETAIL_ARROW_IMAGES;
        let mut detail_arrows = vec![arrow_images.map(|i| textures[i].clone())];
        for path in [
            "gamedata2/GenericTextures800/textures.gtd",
            "gamedata2/GenericTextures1024/textures.gtd",
        ] {
            let bank = TextureSet::parse(payload(path)?).map_err(|e| e.to_string())?;
            action_buttons
                .push([76, 77, 78, 143].map(|i| Surface::from_cached_texture(&bank.textures[i])));
            detail_arrows
                .push(arrow_images.map(|i| Surface::from_cached_texture(&bank.textures[i])));
        }
        let font = TextureSet::parse(payload("gamedata2/font640/textures.gtd")?)
            .map_err(|e| e.to_string())?;
        let read = |n: &str| {
            fs::read(installer.content_join("Standard/fonts").content_join(n))
                .map_err(|e| e.to_string())
        };
        let layout = Layout::new(bounds, [textures[76].width, textures[76].height]);
        let information = ui::mpp_modes(bounds, [textures[13].width, textures[13].height])?;
        let detail_buttons =
            detail_button_bounds(bounds, [textures[97].width, textures[97].height]);
        Ok(Self {
            base,
            title_backgrounds,
            textures,
            action_buttons: action_buttons
                .try_into()
                .map_err(|_| "business action bank count")?,
            detail_arrows: detail_arrows
                .try_into()
                .map_err(|_| "business detail bank count")?,
            display: [640, 480],
            fonts: [
                font.textures[6..8]
                    .iter()
                    .map(Surface::from_cached_texture)
                    .collect(),
                font.textures[4..6]
                    .iter()
                    .map(Surface::from_cached_texture)
                    .collect(),
                font.textures[0..2]
                    .iter()
                    .map(Surface::from_cached_texture)
                    .collect(),
            ],
            tabs: [
                read("tahoma10bldnoantip.tab")?,
                read("tahoma11noantip.tab")?,
                read("cust640p.tab")?,
            ],
            title_fonts: font.textures[2..4]
                .iter()
                .map(Surface::from_cached_texture)
                .collect(),
            title_tab: read("tahoma12bldnoantip.tab")?,
            strings: strings.iter().map(|s| s.to_vec()).collect(),
            modes,
            bounds,
            title_text_bounds,
            detail_buttons,
            information,
            layout,
            color: image
                .game_data()?
                .get(openmt2001::game_data::panels::TEXT_PALETTE)
                .map_err(|e| e.to_string())?
                .colors[0],
            palette: image
                .game_data()?
                .get(openmt2001::game_data::panels::TEXT_PALETTE)
                .map_err(|e| e.to_string())?
                .colors[..18]
                .to_vec(),
            //4406a0 measures font3's W, then adds the explicit +144 gap2.
            report_line_height: i32::from_le_bytes(
                read("tahoma10bldnoantip.tab")?[4 + 55 * 44 + 36..4 + 55 * 44 + 40]
                    .try_into()
                    .unwrap(),
            ) + 2,
        })
    }
    pub fn update_display(&mut self, display: [u32; 2]) {
        // 408da0 uses 432ff0/433010 dimensions from the active image bank,
        // with integer division before centering the three action controls.
        self.display = display;
        let (bank, divisor) = ui::resolution_bank(display);
        let image = &self.action_buttons[bank][0];
        self.layout = Layout::new(
            self.bounds,
            [
                image.width * 640 / divisor[0],
                image.height * 480 / divisor[1],
            ],
        );
        self.detail_buttons = detail_button_bounds(self.bounds, self.detail_size());
    }

    fn detail_size(&self) -> [u32; 2] {
        let (bank, divisor) = ui::resolution_bank(self.display);
        let image = &self.detail_arrows[bank][0];
        [
            image.width * 640 / divisor[0],
            image.height * 480 / divisor[1],
        ]
    }
    fn detail_caption_bounds(&self) -> [f32; 4] {
        let [w, h] = self.detail_size();
        let top = self.bounds[1] + 138.;
        [
            self.bounds[0] + 2. * w as f32 - 5.,
            top,
            self.bounds[2] - w as f32 - (w / 2) as f32 - 5.,
            top + h as f32,
        ]
    }

    pub fn bounds(&self) -> [f32; 4] {
        self.bounds
    }
    pub fn contains(&self, p: [f32; 2]) -> bool {
        hit([0., 0., 196., 320.], p)
    }
    /// Main panel frame 9's P_MAIN_OVERLAY_TOGGLE2, the building view's
    /// Go To Block control. Tutorial 2 enables its native control id 14.
    pub fn go_to_block_contains(&self, p: [f32; 2]) -> bool {
        hit(self.modes[5], p)
    }
    fn money(&self, v: f32) -> Result<Vec<u8>, String> {
        ui::formatted_float_money(
            v,
            &self.strings[2243],
            self.strings[2244].first() != Some(&0x4c),
        )
    }
    fn value_rows(&self, data: &Inspection) -> Result<[(usize, Vec<u8>); 3], String> {
        Ok([
            (1118, self.money(data.base_value)?),
            (
                93,
                data.rent_age.to_string().bytes().map(|b| b - 32).collect(),
            ),
            (
                if data.owned { 1413 } else { 1414 },
                data.trade_price
                    .map(|v| self.money(v))
                    .transpose()?
                    .unwrap_or_default(),
            ),
        ])
    }
    fn conversion_list_bounds(&self) -> [f32; 4] {
        [
            self.bounds[0],
            self.layout.list_top,
            self.bounds[2] - 16.,
            self.bounds[3],
        ]
    }
    fn conversion_list(&self) -> Result<openmt2001::frontend_list::Layout, String> {
        // 41f510 retains horizontal inset1; style0 adds two more units.
        openmt2001::frontend_list::Layout::from_font_with_insets(
            self.conversion_list_bounds(),
            &self.tabs[0],
            [1., 3.],
        )
    }
    fn conversion_rows(&self, data: &Inspection) -> Result<Vec<ConversionTextRow>, String> {
        let bounds = self.conversion_list()?.text_bounds(0);
        let span = bounds[2] - bounds[0];
        let mut rows = Vec::new();
        for (candidate, conversion) in data.conversions.iter().enumerate() {
            let names = list_text_lines(
                &self.tabs[0],
                self.strings
                    .get(conversion.label as usize)
                    .ok_or("conversion name missing")?,
                span - 2.,
            )?;
            // 431a10 measures the last name row and the first incoming quote
            // row. The quote is wrapped in its full-width scratch column.
            let prices = list_text_lines(&self.tabs[0], &self.money(conversion.price)?, span)?;
            let separate = openmt2001::business_report::text::value_wrap(
                [bounds[0], bounds[2]],
                1,
                [
                    ui::text_width(&self.tabs[0], names.last().unwrap(), 1.)?,
                    ui::text_width(&self.tabs[0], &prices[0], 1.)?,
                ],
            )?;
            let price_start = names.len() - 1 + usize::from(separate);
            let count = names.len().max(price_start + prices.len());
            rows.extend((0..count).map(|i| {
                ConversionTextRow {
                    name: names.get(i).cloned().unwrap_or_default(),
                    price: i
                        .checked_sub(price_start)
                        .and_then(|i| prices.get(i))
                        .cloned()
                        .unwrap_or_default(),
                    final_price_line: i + 1 == price_start + prices.len(),
                    candidate: (i == 0).then_some(candidate),
                }
            }));
        }
        Ok(rows)
    }
    fn conversion_extent(&self, data: &Inspection) -> Result<usize, String> {
        Ok(ui::list_slider_extent(
            self.conversion_rows(data)?.len(),
            self.conversion_list()?.visible_rows(),
        ) as usize)
    }
    fn conversion_hit(&self, data: &Inspection, point: [f32; 2], first: usize) -> Option<usize> {
        let rows = self.conversion_rows(data).ok()?;
        let row = self.conversion_list().ok()?.hit(point, first, rows.len())?;
        rows[row].candidate
    }
    fn conversion_scrollbar(&self) -> [f32; 4] {
        [
            self.bounds[2] - 16.,
            self.layout.list_top,
            self.bounds[2],
            self.bounds[3],
        ]
    }
    pub fn prepare(
        &self,
        renderer: &Renderer,
        state: &View,
        name: u32,
    ) -> Result<PreparedScene, String> {
        let surfaces = self.surfaces(state, name)?;
        renderer.prepare(
            &surfaces.iter().map(Surface::draw).collect::<Vec<_>>(),
            Self::PROJECTION,
            None,
        )
    }
    const PROJECTION: [f32; 16] = [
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
        -1.,
        1.,
        0.,
        1.,
    ];
    pub fn prepare_cached<'a>(
        &self,
        cache: &'a mut Option<(u64, Vec<Surface>, PreparedScene)>,
        renderer: &Renderer,
        state: &View,
        name: u32,
    ) -> Result<&'a PreparedScene, String> {
        let generation = renderer.settings_generation();
        let surfaces = self.surfaces(state, name)?;
        let cache_matches = cache
            .as_ref()
            .is_some_and(|(cached_gen, _, _)| *cached_gen == generation);
        if cache_matches {
            let (_, cached_surfaces, scene) = cache.as_mut().expect("checked above");
            if !ui::same_surfaces(cached_surfaces, &surfaces) {
                let draws: Vec<_> = surfaces.iter().map(Surface::draw).collect();
                renderer.refresh_prepared(scene, &draws, Self::PROJECTION, None)?;
                *cached_surfaces = surfaces;
            }
        } else {
            let draws: Vec<_> = surfaces.iter().map(Surface::draw).collect();
            let scene = renderer.prepare(&draws, Self::PROJECTION, None)?;
            *cache = Some((generation, surfaces, scene));
        }
        Ok(&cache.as_ref().expect("cached above").2)
    }
    fn surfaces(&self, state: &View, name: u32) -> Result<Vec<Surface>, String> {
        let mut surfaces = self.base.clone();
        let title = state
            .inspection
            .as_ref()
            .and_then(|data| data.owner_character)
            .and_then(|character| self.title_backgrounds.get(character as usize + 1))
            .unwrap_or(&self.title_backgrounds[0]);
        surfaces.push(title.clone());
        // Shared MPP mode2 title icon: 41edb0 submits GenericTextures slot22
        // at integer logical (35,5), independent of owner selection.
        if state.building.is_some() {
            let mut title_icon = self.textures[22].clone();
            let icon_bounds = [
                35.,
                5.,
                35. + title_icon.width as f32,
                5. + title_icon.height as f32,
            ];
            quad(&mut title_icon, icon_bounds, 0xffffffff);
            surfaces.push(title_icon);
        }
        let mut font = self.fonts[0].clone();
        let mut buttons = self.fonts[1].clone();
        let mut title_font = self.title_fonts.clone();
        let mut graph_font = self.fonts[2].clone();
        let (heading_batch, heading_color, heading_text) = information_heading_style(state.info);
        let mut heading_font = self.fonts[heading_batch].clone();
        let text = |pages: &mut [Surface], bytes: &[u8], rect, right| {
            ui::text_fit(pages, &self.tabs[0], bytes, rect, right, self.color)
        };
        ui::text_widget_style4(
            &mut title_font,
            &self.title_tab,
            self.strings
                .get(name as usize)
                .ok_or("Building name language missing")?,
            self.title_text_bounds,
            self.color,
        )?;
        if let Some(data) = &state.inspection {
            for (i, texture) in [66, 25, 67, 74, 23, 138].into_iter().enumerate() {
                // 0x407970 exposes only admitted modes at their existing
                // rectangles; unavailable tabs leave the column empty.
                if !data.permissions.modes[i] {
                    continue;
                }
                let mut backing = self.textures[if i == 5 {
                    111
                } else if state.mode == i {
                    // 41e3d1 installs the toggle backing in the fifth native slot;
                    // 443080 applies it after the hover/held/disabled states.
                    openmt2001::gameplay_values::panels::SIDE_BUTTON_IMAGES[3]
                } else if state.pressed == Some(i) {
                    openmt2001::gameplay_values::panels::SIDE_BUTTON_IMAGES[1]
                } else if state.hovered == Some(i) {
                    openmt2001::gameplay_values::panels::SIDE_BUTTON_IMAGES[2]
                } else {
                    openmt2001::gameplay_values::panels::SIDE_BUTTON_IMAGES[0]
                }]
                .clone();
                quad(&mut backing, self.modes[i], 0xffffffff);
                surfaces.push(backing);
                let mut icon = self.textures[texture].clone();
                quad(&mut icon, self.modes[i], 0xffffffff);
                surfaces.push(icon);
            }
            if state.mode == 0 {
                // Shared MPP constructor 40dbd2 enables this text widget's
                // native green background before its heading glyphs.
                let mut heading_fill = Surface::solid();
                heading_fill.rect(self.information.header, [self.palette[17]; 4]);
                surfaces.push(heading_fill);
                // 0x409d00 draws the two-tab strip and its band with 0x41f990.
                surfaces.extend(ui::tab_strip_surfaces(
                    &[ui::SELECTED_TAB_IMAGE, ui::TAB_IMAGE].map(|i| self.textures[i].clone()),
                    self.bounds,
                    2,
                    Some(state.info),
                    true,
                ));
                for (i, icon) in [292, 67].into_iter().enumerate() {
                    // The same 0x41dcf0 info tabs as the block panel's row.
                    let phase = ui::TabState::of(
                        state.info == i,
                        false,
                        state.pressed == Some(100 + i),
                        state.hovered == Some(100 + i),
                    );
                    let mut button = self.textures[phase.backing_image()].clone();
                    quad(&mut button, self.information.buttons[i], 0xffffffff);
                    surfaces.push(button);
                    let mut icon = self.textures[icon].clone();
                    quad(
                        &mut icon,
                        ui::mpp_icon(self.information.buttons[i])?,
                        0xffffffff,
                    );
                    surfaces.push(icon);
                }
                // 41e6e1 uses style4: center both axes at the native font size.
                ui::text_widget_style4(
                    &mut heading_font,
                    &self.tabs[heading_batch],
                    &self.strings[heading_text],
                    self.information.header,
                    self.palette[heading_color],
                )?;
                if state.info == 1 {
                    //408c50 uses the separate+8c list: top+40, font3 offset3.
                    let values = self.value_rows(data)?;
                    for (row, (label, value)) in values.into_iter().enumerate() {
                        let y = self.bounds[1] + 43. + row as f32 * self.report_line_height as f32;
                        text(
                            &mut font,
                            &self.strings[label],
                            [self.bounds[0], y, self.bounds[2], self.bounds[1] + 140.],
                            false,
                        )?;
                        ui::text_fit(
                            &mut font,
                            &self.tabs[0],
                            &value,
                            [
                                self.bounds[0],
                                y,
                                self.bounds[2] - 4.,
                                self.bounds[1] + 140.,
                            ],
                            true,
                            self.palette[9],
                        )?;
                    }
                }
            }
            if state.mode == 0 && state.info == 0 {
                use openmt2001::business_report::Value;
                //430210 appends one literal-space row to both text columns.
                //The class2 report exits after three rows; normal reports have
                //one leading blank and a blank before the three account totals.
                let summary = data.report.summary.iter().enumerate().map(|(i, row)| {
                    (
                        if data.report.expenses.is_empty() || i < 4 {
                            i + 1
                        } else {
                            i + 2
                        },
                        row,
                    )
                });
                let detail = match state.detail {
                    1 => data.report.income.as_slice(),
                    2 => data.report.expenses.as_slice(),
                    _ => &[],
                }
                .iter()
                .enumerate()
                .map(|(i, row)| (i + 12, row));
                let header = if state.detail == 1 { 65 } else { 72 };
                let heading_lines = list_text_lines(
                    &self.tabs[0],
                    &self.strings[header],
                    self.bounds[2] - self.bounds[0] - 2.,
                )?;
                let heading_extra = if matches!(state.detail, 1 | 2) {
                    heading_lines.len() - 1
                } else {
                    0
                };
                let mut extra_rows = 0usize;
                let mut summary_overflows = 0usize;
                for (slot, row) in summary.chain(detail) {
                    let value = match &row.value {
                        Value::Language(id) => self.strings[*id as usize].clone(),
                        Value::Owner(0) => self.strings[1116].clone(),
                        Value::Owner(_) => data
                            .owner_name
                            .iter()
                            .copied()
                            .take_while(|b| *b != 0)
                            .map(|b| b - 32)
                            .collect(),
                        Value::Money(v) => self.money(*v)?,
                        Value::IntegerMoney(v) => ui::integer_money(
                            *v,
                            &self.strings[2243],
                            self.strings[2244].first() != Some(&0x4c),
                        ),
                        Value::Number(v) => report_number_glyphs(*v)?,
                        Value::Integer(v) => {
                            (*v as i32).to_string().bytes().map(|b| b - 32).collect()
                        }
                        Value::Empty => Vec::new(),
                    };
                    let y = self.bounds[1]
                        + 33.
                        + (slot + extra_rows + if slot >= 12 { heading_extra } else { 0 }) as f32
                            * self.report_line_height as f32;
                    if slot >= 12 && row.label == 66 {
                        // 406d00/406e50 mark the next (total) row; 42f740
                        // draws its rule after all preceding wrapped rows.
                        let mut rule = Surface::solid();
                        rule.line(
                            [self.bounds[0] + 1., y + 2.],
                            [self.bounds[2] - 1., y + 2.],
                            openmt2001::gameplay_values::panels::REPORT_SUBTOTAL_RULE_COLOR,
                        );
                        surfaces.push(rule);
                    }
                    text(
                        &mut font,
                        &self.strings[row.label as usize],
                        [self.bounds[0], y, self.bounds[2], self.bounds[3]],
                        false,
                    )?;
                    let wrap = openmt2001::business_report::text::value_wrap(
                        [self.bounds[0], self.bounds[2]],
                        1,
                        [
                            ui::text_width(&self.tabs[0], &self.strings[row.label as usize], 1.)?,
                            ui::text_width(&self.tabs[0], &value, 1.)?,
                        ],
                    )?;
                    let value_y = y + if wrap {
                        self.report_line_height as f32
                    } else {
                        0.
                    };
                    let style = if row.label == 1412 {
                        data.report.highlight
                    } else {
                        [9, 0, 0]
                    };
                    let color = self.palette[usize::from(
                        openmt2001::business_report::text::palette_index(style, state.logic_tick),
                    )];
                    ui::text_fit(
                        &mut font,
                        &self.tabs[0],
                        &value,
                        [self.bounds[0], value_y, self.bounds[2] - 4., self.bounds[3]],
                        true,
                        color,
                    )?;
                    if wrap {
                        extra_rows += 1;
                        if slot < 12 {
                            summary_overflows += 1;
                        }
                    }
                }
                if matches!(state.detail, 1 | 2) {
                    //The explicit type1 list header is separate from widget+24.
                    let y = self.bounds[1]
                        + 33.
                        + (11 + summary_overflows) as f32 * self.report_line_height as f32;
                    // 42fa34 backs the heading across the full list width,
                    // from ten units above the following physical row.
                    let bottom = y + heading_lines.len() as f32 * self.report_line_height as f32;
                    let mut band = Surface::solid();
                    band.rect(
                        [self.bounds[0], bottom - 10., self.bounds[2], bottom],
                        [self.palette[17]; 4],
                    );
                    surfaces.push(band);
                    for (line, text) in heading_lines.iter().enumerate() {
                        paint_list_line(
                            &mut font,
                            &self.tabs[0],
                            text,
                            [
                                self.bounds[0].trunc() + 3.,
                                y.trunc() + line as f32 * self.report_line_height as f32,
                            ],
                            self.palette[16],
                        )?;
                    }
                }
            }
            if state.mode == 0
                && state.info == 0
                && state.detail == 0
                && !data.report.expenses.is_empty()
            {
                let graph = &data.graph;
                let mut plot = Surface::solid();
                let [l, t, w, h] = graph.rect;
                plot.rect([l, t, l + w, t + h], [0xff000000; 4]);
                for item in graph.axes()? {
                    use openmt2001::business_report::AxisItem;
                    match item {
                        AxisItem::Rectangle { bounds, color } => plot.rect(bounds, [color; 4]),
                        AxisItem::Label {
                            position,
                            value,
                            format,
                            mode,
                            flags,
                        } => {
                            let glyphs = match (mode, format) {
                                (0, 0) => format!("{value:.0}")
                                    .bytes()
                                    .map(|b| b - 32)
                                    .collect::<Vec<_>>(),
                                (1, _) => ui::integer_money(
                                    openmt2001::x87::Sum::from_f32(value)?.ftol_low_word(),
                                    &self.strings[2243],
                                    self.strings[2244].first() != Some(&0x4c),
                                ),
                                _ => return Err("unsupported original graph label format".into()),
                            };
                            //42ce80 centers using integral half-width/half-height;
                            //4e75f0 measures max(glyph height+offset)-min(offset).
                            let width = ui::text_width(&self.tabs[2], &glyphs, 1.)?;
                            let mut low = 999i32;
                            let mut high = 0i32;
                            for &glyph in &glyphs {
                                let at = 4 + usize::from(glyph) * 44;
                                let height = i32::from_le_bytes(
                                    self.tabs[2][at + 36..at + 40].try_into().unwrap(),
                                );
                                let offset = i32::from_le_bytes(
                                    self.tabs[2][at + 40..at + 44].try_into().unwrap(),
                                );
                                low = low.min(offset);
                                high = high.max(offset + height);
                            }
                            let half = [width / 2, (high - low) / 2];
                            let mut origin =
                                [position[0] - half[0] as f32, position[1] - half[1] as f32];
                            for (bit, axis, delta) in [
                                (1, 0, half[0] + 6),
                                (2, 0, -half[0] - 6),
                                (4, 1, -half[1] - 2),
                                (8, 1, half[1] + 2),
                            ] {
                                if flags & bit != 0 {
                                    origin[axis] += delta as f32;
                                }
                            }
                            ui::text(
                                &mut graph_font,
                                &self.tabs[2],
                                &glyphs,
                                [origin[0], origin[1], 640., 480.],
                                false,
                                0xffffffff,
                            )?;
                        }
                    }
                }
                for vertices in graph.stroke()? {
                    plot.quad(vertices, [[0., 0.]; 4], [0x9fbf0000; 4]);
                }
                surfaces.push(plot);
            }
            if state.mode == 0 && state.info == 0 && !data.report.expenses.is_empty() {
                // 0x407380/0x409bb0 place this navy fill behind the ordinary
                // business selector; class-2 reports have no expense rows.
                let mut selector_band = Surface::solid();
                let top = self.bounds[1] + 142.;
                selector_band.rect(
                    [
                        self.detail_buttons[0][0] + 2.,
                        top,
                        self.detail_buttons[1][0] + 5.,
                        top + self.detail_size()[1] as f32 - 4.,
                    ],
                    [0xcc183088; 4],
                );
                surfaces.push(selector_band);
                for (i, rect) in self.detail_buttons.iter().enumerate() {
                    let phase = if state.pressed == Some(7 + i) {
                        2
                    } else if state.hovered == Some(7 + i) {
                        1
                    } else {
                        0
                    };
                    let (bank, _) = ui::resolution_bank(self.display);
                    let mut arrow = self.detail_arrows[bank][i * 3 + phase].clone();
                    quad(&mut arrow, *rect, 0xffffffff);
                    surfaces.push(arrow);
                }
                // 407b07 creates a font3/style4 widget, centered on both axes.
                ui::text_widget_style4(
                    &mut font,
                    &self.tabs[0],
                    &self.strings[1502 + state.detail],
                    self.detail_caption_bounds(),
                    self.color,
                )?;
            }
            let sell = data.owned;
            let (label, price, enabled) = match state.mode {
                2 => (
                    if sell { 1416 } else { 1415 },
                    data.trade_price,
                    data.permissions.trade.is_some(),
                ),
                3 => (
                    85,
                    state
                        .selected
                        .and_then(|i| data.conversions.get(i))
                        .map(|v| v.price),
                    data.permissions.convert && state.selected.is_some(),
                ),
                4 => (88, data.demolition_price, data.permissions.demolish),
                _ => (0, None, false),
            };
            if matches!(state.mode, 2..=4) {
                if state.mode == 4 && !data.owned {
                    // 4085e0 writes 82 into the description widget +c4 when the
                    // business owner is not the current player. The Demolish
                    // tab is owner-only, so normal play never reaches this.
                    ui::text_widget_style4(
                        &mut font,
                        &self.tabs[0],
                        &self.strings[82],
                        self.layout.description,
                        0xffffffff,
                    )?;
                } else if matches!(state.mode, 3 | 4) {
                    let dialog = crate::human_dialog::Dialog {
                        body: 9,
                        arguments: [
                            crate::human_dialog::Argument::name(&data.owner_name),
                            crate::human_dialog::Argument::Language(if state.mode == 4 {
                                data.demolition_label
                            } else {
                                data.business_label
                            }),
                            crate::human_dialog::Argument::Integer(0),
                        ],
                        argument_count: 2,
                        ..Default::default()
                    };
                    let text = dialog.paragraphs(&self.strings)?.remove(0);
                    // 408da0 configures the owner caption with centered style4.
                    ui::text_widget_style4(
                        &mut font,
                        &self.tabs[0],
                        &text,
                        self.layout.description,
                        0xffffffff,
                    )?;
                }

                if state.mode == 2 {
                    // 407f60 fills the same capital/lease rows as 408c50, then
                    // row 1413 (the sale price) for the owner or row 1414 for a
                    // landlord's takeover. It never writes the description.
                    for (row, (label, value)) in self.value_rows(data)?.into_iter().enumerate() {
                        let y = self.bounds[1] + 3. + row as f32 * self.report_line_height as f32;
                        let rect = [
                            self.bounds[0],
                            y,
                            self.bounds[2] - 4.,
                            self.layout.action[1],
                        ];
                        text(&mut font, &self.strings[label], rect, false)?;
                        ui::text_fit(
                            &mut font,
                            &self.tabs[0],
                            &value,
                            rect,
                            true,
                            self.palette[9],
                        )?;
                    }
                } else if state.mode == 4 || price.is_some() {
                    // 0x406a80 draws both Refurbish quote texts only after a
                    // selection; 0x408430 supplies that target's amount.
                    let caption = if state.mode == 3 { 87 } else { 84 };
                    text(&mut font, &self.strings[caption], self.layout.quote, false)?;
                    if let Some(price) = price {
                        ui::text_fit(
                            &mut font,
                            &self.tabs[0],
                            &self.money(price)?,
                            self.layout.quote,
                            true,
                            self.palette[9],
                        )?;
                    }
                }
                let bank = ui::resolution_bank(self.display).0;
                let mut action =
                    self.action_buttons[bank][if !enabled || state.action_pending.is_some() {
                        3
                    } else if state.pressed == Some(6) {
                        2
                    } else if state.hovered == Some(6) {
                        1
                    } else {
                        0
                    }]
                    .clone();
                quad(&mut action, self.layout.action, 0xffffffff);
                surfaces.push(action);
                let w = ui::text_width(&self.tabs[1], &self.strings[label], 1.)? as f32;
                let [l, t, r, b] = self.layout.action;
                ui::text_fit(
                    &mut buttons,
                    &self.tabs[1],
                    &self.strings[label],
                    [(l + r - w) * 0.5, t + 2., r, b],
                    false,
                    self.color,
                )?;
                if state.mode == 3 {
                    let list = self.conversion_list()?;
                    let rows = self.conversion_rows(data)?;
                    // 4326d0 includes one final blank slot after the physical
                    // text rows, including wrapped names and overflow quotes.
                    let maximum = ui::list_slider_extent(rows.len(), list.visible_rows());
                    let first = state.scroll.min(maximum as usize);
                    for (visible, row) in rows
                        .iter()
                        .skip(first)
                        .take(list.visible_rows())
                        .enumerate()
                    {
                        let rect = list.text_bounds(visible);
                        let mut tint = Surface::solid();
                        ui::list_highlight(
                            &mut tint,
                            list,
                            visible,
                            row.candidate.is_some_and(|i| state.selected == Some(i)),
                            row.candidate.is_some_and(|i| state.hovered == Some(9 + i)),
                            state.ui_tick,
                        );
                        surfaces.push(tint);
                        paint_list_line(
                            &mut font,
                            &self.tabs[0],
                            &row.name,
                            list.text_origin(visible),
                            self.color,
                        )?;
                        // 4406a0 style2 rounds the right-aligned origin before
                        // adding trunc(left); the second column's inset is 3.
                        let width = ui::text_width(&self.tabs[0], &row.price, 1.)? as f64;
                        let x = rect[0].trunc()
                            + ((f64::from(rect[2]) - f64::from(rect[0]) - width - 3. + 0.5).trunc()
                                as f32);
                        paint_list_line(
                            &mut font,
                            &self.tabs[0],
                            &row.price,
                            [x, rect[1]],
                            // 431a10 styles the final incoming quote row.
                            self.palette[if row.final_price_line { 9 } else { 0 }],
                        )?;
                    }
                    let mut slider = Surface::solid();
                    let mut controls = Vec::new();
                    ui::Slider {
                        bounds: self.conversion_scrollbar(),
                        vertical: true,
                        value: first as f32,
                        range: [0., maximum as f32],
                        pointer: state.pointer,
                        pressed: state.scroll_capture,
                    }
                    .paint_with_extent(
                        &mut slider,
                        &mut controls,
                        &self.textures,
                        maximum,
                    );
                    surfaces.push(slider);
                    surfaces.extend(controls);
                }
            }
        }
        if let Some(error) = &state.error {
            let glyphs = error
                .bytes()
                .filter(|b| *b >= 32)
                .map(|b| b - 32)
                .collect::<Vec<_>>();
            text(&mut font, &glyphs, [32., 285., 184., 313.], false)?;
        }
        surfaces.extend(font);
        surfaces.extend(heading_font);
        surfaces.extend(buttons);
        surfaces.extend(title_font);
        surfaces.extend(graph_font);
        Ok(surfaces)
    }
}
#[derive(Default)]
pub struct View {
    pub building: Option<usize>,
    pub inspection: Option<Inspection>,
    pub pending: Option<mpsc::Receiver<Result<Inspection, String>>>,
    pub action_pending: Option<mpsc::Receiver<Result<bool, String>>>,
    pub mode: usize,
    /// Native controller+2c information choice, separate from green mode+1c.
    pub info: usize,
    pub detail: usize,
    pub logic_tick: u32,
    /// Original 822d38 UI clock, which continues while the world is paused.
    pub ui_tick: u32,
    pub selected: Option<usize>,
    pub scroll: usize,
    pub action: Option<openmt2001::business_controls::Action>,
    pub navigation: Option<usize>,
    pub error: Option<String>,
    pressed: Option<usize>,
    conversion_held: bool,
    candidate_serviced: bool,
    hovered: Option<usize>,
    pointer: Option<[f32; 2]>,
    scroll_capture: Option<[f32; 2]>,
    scroll_repeat: ui::ButtonRepeat,
    tutorial_control: Option<u32>,
    tutorial_producer: Option<(u32, u32)>,
    pub refresh: bool,
    activity: Option<(
        openmt2001::primary_report_activity::OperationsQuery,
        openmt2001::primary_report_activity::Stream<
            openmt2001::primary_report_activity::OperationsQuery,
            Inspection,
        >,
    )>,
}
impl View {
    pub fn activity_frame(
        &mut self,
        admitted: bool,
        bounds: [f32; 4],
    ) -> Result<Option<openmt2001::primary_report_activity::OperationsWatch>, String> {
        use openmt2001::primary_report_activity::{OperationsQuery, Stream};
        let Some(building) = self.building else {
            self.activity = None;
            return Ok(None);
        };
        let query = OperationsQuery { building, bounds };
        let watch = if self.activity.as_ref().is_none_or(|(key, _)| *key != query) {
            let stream = Stream::new(query);
            let watch = stream.watch();
            self.activity = Some((query, stream));
            Some(watch)
        } else {
            None
        };
        let update = self.activity.as_ref().unwrap().1.frame(
            admitted && !self.refresh && self.pending.is_none() && self.action_pending.is_none(),
        )?;
        if let Some(update) = update {
            self.apply_inspection(update);
        }
        Ok(watch)
    }

    fn apply_inspection(&mut self, result: Result<Inspection, String>) {
        match result {
            Ok(inspection) if Some(inspection.building) == self.building => {
                if inspection.permissions.reset_management_mode && matches!(self.mode, 2..=4) {
                    self.mode = 0;
                }
                self.inspection = Some(inspection);
                self.error = None;
            }
            Ok(_) => (),
            Err(error) => {
                self.inspection = None;
                self.error = Some(error);
            }
        }
    }

    pub fn select(&mut self, building: Option<usize>) {
        if self.building != building {
            *self = Self {
                building,
                // 407970 restores the selector/information/detail choices;
                // poll applies the new target's independent action/visibility gates.
                mode: self.mode,
                info: self.info,
                detail: self.detail,
                scroll: self.scroll,
                logic_tick: self.logic_tick,
                ui_tick: self.ui_tick,
                refresh: building.is_some(),
                ..Self::default()
            };
        }
    }
    /// Original 0x407660 keeps selection, leaves only trade mode, and resets
    /// the information choice/subcontrols before refreshing the selected rows.
    pub fn trade_completed(&mut self, building: usize) {
        if self.building != Some(building) {
            return;
        }
        if self.mode == 2 {
            self.mode = 0;
        }
        self.info = 0;
        self.selected = None;
        self.pressed = None;
        self.hovered = None;
        self.scroll_capture = None;
        self.action = None;
        // Discard a pre-completion inspection; request the applied state.
        self.pending = None;
        self.refresh = true;
    }
    pub fn poll(&mut self) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(result) => {
                    self.pending = None;
                    self.apply_inspection(result);
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.error = Some("Building worker disconnected".into());
                }
            }
        }
        if let Some(rx) = &self.action_pending {
            match rx.try_recv() {
                Ok(result) => {
                    self.action_pending = None;
                    match result {
                        Ok(submitted) => {
                            self.refresh = true;
                            // 4073a0 clears the candidate only after acceptance.
                            if submitted {
                                self.selected = None;
                            }
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.action_pending = None;
                    self.error = Some("Building worker disconnected".into());
                }
            }
        }
    }
    /// 4326d0 sizes wheel scrolling from rendered text rows, including wraps.
    pub fn scroll_by(&mut self, assets: &Assets, delta: i32) {
        let maximum = self
            .inspection
            .as_ref()
            .map_or(0, |data| assets.conversion_extent(data).unwrap_or(0));
        self.scroll = (self.scroll as i64 - i64::from(delta)).clamp(0, maximum as i64) as usize;
    }
    fn scroll_to_pointer(&mut self, assets: &Assets, point: [f32; 2]) {
        if let Some(data) = &self.inspection {
            let maximum = assets.conversion_extent(data).unwrap_or(0);
            self.scroll = (ui::slider_selection(
                ui::slider_track(assets.conversion_scrollbar(), true),
                point[1],
                maximum as i32,
                true,
            ) as usize)
                .min(maximum);
        }
    }
    pub fn captured(&self) -> bool {
        self.pressed.is_some() || self.conversion_held
    }
    pub fn cancel_press(&mut self) {
        self.pressed = None;
        self.conversion_held = false;
        self.candidate_serviced = false;
        self.scroll_capture = None;
        self.scroll_repeat.cancel();
    }
    fn scroll_arrow(&mut self, assets: &Assets, arrow: usize) {
        let maximum = self
            .inspection
            .as_ref()
            .map_or(0, |data| assets.conversion_extent(data).unwrap_or(0));
        self.scroll = if arrow == 200 {
            self.scroll.saturating_sub(1)
        } else {
            self.scroll.saturating_add(1)
        }
        .min(maximum);
    }
    fn select_candidate(&mut self, row: usize) {
        self.selected = Some(row);
        // 408430 publishes the tutorial event after refreshing the quote.
        self.tutorial_control = Some(7);
        self.tutorial_producer = Some((40, 7));
    }
    /// 431c90 selects candidates on held service; 431f50 repeats arrows.
    pub fn held_update(&mut self, assets: &Assets) {
        if self.mode != 3 || self.inspection.is_none() {
            self.scroll_repeat.cancel();
        } else if self.pressed == Some(202) {
            // 432360 changes track position only during held input.
            if let Some(point) = self.pointer {
                self.scroll_to_pointer(assets, point);
            }
        } else if self.conversion_held {
            self.candidate_serviced = true;
            if let Some(row) = self.pointer.and_then(|p| {
                let data = self.inspection.as_ref()?;
                (data.permissions.convert && data.owned && self.action_pending.is_none())
                    .then(|| assets.conversion_hit(data, p, self.scroll))
                    .flatten()
            }) {
                self.select_candidate(row);
            }
        } else if let Some(arrow @ 200..=201) = self.pressed
            // 0x443360 keeps counting while captured; 0x432360 admits
            // pulses over either arrow, using the originally pressed child.
            && self.scroll_repeat.held()
            && matches!(self.hovered, Some(200..=201))
        {
            self.scroll_arrow(assets, arrow);
        }
    }
    pub fn tutorial_control_pressed(&self) -> bool {
        self.captured()
    }
    pub fn take_tutorial_control(&mut self) -> Option<u32> {
        self.tutorial_control.take()
    }
    pub fn take_tutorial_producer(&mut self) -> Option<(u32, u32)> {
        let producer = self.tutorial_producer.take();
        if producer.is_some() && self.tutorial_control == Some(7) {
            self.tutorial_control = None;
        }
        producer
    }
    // 0x4308b0 admits the list rectangle, including blank/continuation rows.
    fn conversion_list_hit(&self, assets: &Assets, point: Option<[f32; 2]>) -> bool {
        self.mode == 3
            && self.action_pending.is_none()
            && self
                .inspection
                .as_ref()
                .is_some_and(|data| data.owned && data.permissions.convert)
            && point.is_some_and(|p| hit(assets.conversion_list_bounds(), p))
    }
    /// Registered control IDs are distinct from the callbacks of list children.
    pub fn tutorial_control_at(&mut self, assets: &Assets, point: Option<[f32; 2]>) -> Option<u32> {
        self.pointer(assets, point);
        if self.conversion_list_hit(assets, point) {
            return Some(40);
        }
        match self.hovered? {
            mode @ 0..=5 => Some(9 + mode as u32),
            6 => match self.mode {
                3 => Some(38),
                4 => Some(39),
                _ => None,
            },
            7 => Some(36),
            8 => Some(37),
            100..=101 => Some(15 + (self.hovered.unwrap() - 100) as u32),
            200..=202 => None,
            9.. => Some(40),
        }
    }
    pub fn pointer(&mut self, assets: &Assets, point: Option<[f32; 2]>) {
        self.pointer = point;
        if self.mode == 3
            && let Some(data) = &self.inspection
        {
            self.scroll = self.scroll.min(assets.conversion_extent(data).unwrap_or(0));
        }
        self.hovered = self.cursor_target(assets, point);
    }
    /// 407970 installs captions on the primary modes and two information choices.
    pub fn caption_at(&self, assets: &Assets, point: Option<[f32; 2]>) -> Option<(usize, u32)> {
        let target = self.cursor_target(assets, point)?;
        let identifier = match target {
            0..=5 => openmt2001::gameplay_values::panels::BUSINESS_MODE_CAPTION_IDS[target],
            100..=101 => {
                openmt2001::gameplay_values::panels::BUSINESS_INFORMATION_CAPTION_IDS[target - 100]
            }
            _ => return None,
        };
        Some((target, identifier))
    }
    /// Read the same enabled controls as pointer routing without changing input.
    pub fn enabled_cursor_hover(&self, assets: &Assets, point: Option<[f32; 2]>) -> bool {
        self.cursor_target(assets, point).is_some()
    }
    /// Conversion rows and the scrollbar track are list controls, not buttons.
    pub fn click_target(&self, assets: &Assets, point: Option<[f32; 2]>) -> Option<usize> {
        self.cursor_target(assets, point)
            .filter(|id| matches!(id, 0..=8 | 100..=101 | 200..=201))
            .filter(|id| {
                !matches!(id, 200..=201)
                    || self.inspection.as_ref().is_some_and(|data| {
                        assets
                            .conversion_extent(data)
                            .is_ok_and(|maximum| maximum > 0)
                    })
            })
    }
    fn cursor_target(&self, assets: &Assets, point: Option<[f32; 2]>) -> Option<usize> {
        let data = self.inspection.as_ref()?;
        let mode = (0..6)
            .find(|&i| data.permissions.modes[i] && point.is_some_and(|p| hit(assets.modes[i], p)));
        let action = self.action_pending.is_none()
            && point.is_some_and(|p| hit(assets.layout.action, p))
            && match self.mode {
                2 => data.permissions.trade.is_some(),
                3 => data.permissions.convert && self.selected.is_some(),
                4 => data.permissions.demolish,
                _ => false,
            };
        let information = (self.mode == 0)
            .then(|| (0..2).find(|&i| point.is_some_and(|p| hit(assets.information.buttons[i], p))))
            .flatten();
        let detail = (self.mode == 0 && self.info == 0 && !data.report.expenses.is_empty())
            .then(|| (0..2).find(|&i| point.is_some_and(|p| hit(assets.detail_buttons[i], p))))
            .flatten();
        let row = (self.mode == 3
            && data.permissions.convert
            && data.owned
            && self.action_pending.is_none())
        .then(|| point.and_then(|p| assets.conversion_hit(data, p, self.scroll)))
        .flatten();
        let scrollbar = (self.mode == 3
            && assets
                .conversion_extent(data)
                .is_ok_and(|maximum| maximum > 0))
        .then(|| {
            point.and_then(|p| {
                let bounds = assets.conversion_scrollbar();
                ui::slider_arrows(bounds, true)
                    .into_iter()
                    .position(|r| hit(r, p))
                    .map(|i| 200 + i)
                    .or_else(|| hit(ui::slider_track(bounds, true), p).then_some(202))
            })
        })
        .flatten();
        mode.or(information.map(|i| 100 + i))
            .or(action.then_some(6))
            .or(detail.map(|i| 7 + i))
            .or(scrollbar)
            .or(row.map(|i| 9 + i))
    }
    pub fn mouse(&mut self, assets: &Assets, point: Option<[f32; 2]>, down: bool) {
        self.pointer(assets, point);
        self.conversion_held = down && self.conversion_list_hit(assets, point);
        if down {
            self.candidate_serviced = false;
        }
        if down && matches!(self.hovered, Some(200..=202)) {
            self.pressed = self.hovered;
            self.scroll_capture = point;
            if let Some(arrow @ 200..=201) = self.hovered {
                self.scroll_repeat.press();
                self.scroll_arrow(assets, arrow);
            }
            return;
        }
        if !down {
            self.scroll_capture = None;
            self.scroll_repeat.cancel();
        }
        let Some(data) = &self.inspection else {
            if !down {
                self.pressed = None;
            }
            return;
        };
        if down {
            self.pressed = self.hovered;
            // 408da0 sets LEFT to mode 3; RIGHT retains default mode 2.
            if self.hovered == Some(8) {
                self.detail = (self.detail + 1) % 3;
                self.tutorial_control = Some(37);
            }
            return;
        }
        let prior = self.pressed.take();
        if prior.is_none() || prior != self.hovered {
            return;
        }
        match prior.unwrap() {
            0..=5 => {
                let mode = prior.unwrap();
                // Original41ff49 emits9+the admitted mode index.
                self.tutorial_control = Some(9 + mode as u32);
                if matches!(mode, 1 | 5) {
                    // 408880/408810 leave the retained selector at summary
                    // when opening adjustment or returning to the property.
                    self.mode = 0;
                    self.navigation = Some(mode);
                } else {
                    self.mode = mode;
                    self.selected = None;
                    self.scroll = 0;
                    self.refresh = true;
                }
            }
            7 => {
                self.detail = (self.detail + 2) % 3;
                self.tutorial_control = Some(36);
            }
            6 => {
                self.action = match self.mode {
                    2 => Some(openmt2001::business_controls::Action::Trade),
                    3 => self
                        .selected
                        .and_then(|i| data.conversions.get(i))
                        .map(|v| openmt2001::business_controls::Action::Convert {
                            selected_label: v.label,
                        }),
                    4 => Some(openmt2001::business_controls::Action::Demolish),
                    _ => None,
                };
                if self.action.is_some() {
                    self.tutorial_control = match self.mode {
                        3 => Some(38),
                        4 => Some(39),
                        _ => None,
                    };
                }
            }
            index @ 100..=101 => {
                self.info = index - 100;
                self.tutorial_control = Some(15 + self.info as u32);
            }
            _ if self.mode == 3
                && !self.candidate_serviced
                && data.permissions.convert
                && data.owned
                && self.action_pending.is_none() =>
            {
                // 431c90/43c8e0 select only on a sampled hold. Preserve the
                // frontend's quick-tap accommodation when both edges arrive
                // before that service; a serviced drag has already committed.
                if let Some(row) = point.and_then(|p| assets.conversion_hit(data, p, self.scroll)) {
                    self.select_candidate(row);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tutorial_two_tests {
    #[test]
    #[ignore = "requires original v1.4 main-panel mesh and fonts"]
    fn original_go_to_block_overlay_is_tutorial_two_target() {
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let executable = read("OPENMT2001_EXE");
        let index =
            openmt2001::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let parameter = openmt2001::fixtures::path("PARAMETERS");
        let installer = parameter.parent().unwrap().parent().unwrap();
        let assets = super::Assets::load(&index, &archive, installer, &[], &executable).unwrap();
        let panel = index
            .find("gamedata2/brand_new_panels/main_panel_v2.tm")
            .unwrap();
        let mesh = openmt2001::mesh::CachedMesh::parse(
            &archive[panel.offset as usize..(panel.offset + panel.length) as usize],
        )
        .unwrap();
        let region = openmt2001::ui_mesh::regions(&mesh, 9)
            .unwrap()
            .into_iter()
            .find(|region| region.name == "P_MAIN_OVERLAY_TOGGLE2")
            .unwrap();
        assert_eq!(assets.modes[5], region.bounds);
        assert_eq!(
            region.bounds.map(|value| value.round() as i32),
            [6, 275, 28, 297]
        );
        assert!(assets.go_to_block_contains([20., 288.]));
        assert!(!assets.go_to_block_contains([29., 288.]));
        assert!(!assets.go_to_block_contains([20., 270.]));
        let script = std::fs::read_to_string(
            openmt2001::fixtures::path("ORIGINAL_SCRIPTS").join("TUTORIAL2/hub.lua"),
        )
        .unwrap();
        assert!(script.contains("Interface.AddArrow( 29, 288 )"));
        assert!(script.contains("Interface.EnableControl(TUT_MPP_GREENBUTTON_6)"));
    }
}

/// The original-backed panel assets the tests and captures load.
#[cfg(any(test, feature = "test-support"))]
pub fn original_assets() -> (Assets, Vec<u8>) {
    let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
    let directory = read("OPENMT2001_ARCHIVE_DIR");
    let archive = read("OPENMT2001_ARCHIVE_BIN");
    let exe = read("OPENMT2001_EXE");
    let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let parameters = openmt2001::fixtures::path("PARAMETERS");
    let installer = parameters.parent().unwrap().parent().unwrap();
    let executable = openmt2001::fixtures::path("EXE");
    let language = executable
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("US/language/usa");
    let offsets = fs::read(language.join("tycoon.off")).unwrap();
    let bytes = fs::read(language.join("tycoon.bin")).unwrap();
    let mut at = 0;
    let strings = offsets
        .as_chunks::<2>()
        .0
        .iter()
        .map(|n| {
            let end = at + u16::from_le_bytes(*n) as usize;
            let text = &bytes[at..end];
            at = end;
            text
        })
        .collect::<Vec<_>>();
    //4922e0 replaces currency/property placeholders before Main is shown.
    let localized = crate::tooltip::localized_strings(installer, &strings).unwrap();
    let strings = localized.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let assets = Assets::load(&index, &archive, installer, &strings, &exe).unwrap();
    assert_eq!(assets.strings[2243], [4], "USA currency is encoded $");
    (assets, exe)
}

#[cfg(all(any(test, feature = "test-support"), feature = "capture"))]
pub fn capture_inspection(data: &Inspection) {
    let Ok(path) = std::env::var("OPENMT2001_BUILDING_PANEL_CAPTURE") else {
        return;
    };
    let (assets, _) = original_assets();
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        desc.backends = wgpu::Backends::DX12;
    }
    let renderer = pollster::block_on(Renderer::new(desc)).unwrap();
    let mut state = View {
        building: Some(data.building),
        inspection: Some(data.clone()),
        selected: (!data.conversions.is_empty()).then_some(0),
        ..Default::default()
    };
    for (mode, detail) in [(0, 0), (0, 1), (0, 2), (2, 0), (3, 0), (4, 0)] {
        state.mode = mode;
        state.detail = detail;
        let panel = assets
            .prepare(&renderer, &state, data.demolition_label)
            .unwrap();
        crate::capture_test::capture_standalone(
            &renderer,
            &panel,
            &format!("{path}-live-{mode}-{detail}.png"),
        );
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn city_press_click_business_admission_and_silent_list_controls() {
        use super::*;
        let rect = |i: usize| [i as f32 * 20., 10., i as f32 * 20. + 10., 20.];
        let assets = Assets {
            base: vec![],
            title_backgrounds: vec![],
            textures: vec![],
            action_buttons: std::array::from_fn(|_| std::array::from_fn(|_| Surface::solid())),
            detail_arrows: std::array::from_fn(|_| std::array::from_fn(|_| Surface::solid())),
            display: [640, 480],
            fonts: Default::default(),
            tabs: [ui::synthetic_text_font(6, 9), vec![], vec![]],
            title_fonts: vec![],
            title_tab: vec![],
            strings: vec![vec![]; 2245],
            modes: std::array::from_fn(rect),
            bounds: [0., 0., 180., 300.],
            title_text_bounds: [0.; 4],
            layout: Layout {
                action: rect(6),
                description: [0.; 4],
                quote: [0.; 4],
                list_top: 100.,
            },
            detail_buttons: [rect(7), rect(8)],
            information: ui::MppModes {
                buttons: std::array::from_fn(|i| rect(i + 9)),
                icons: [[0.; 4]; 4],
                header: [0.; 4],
            },
            color: 0,
            palette: vec![],
            report_line_height: 10,
        };
        let mut view = View {
            building: Some(4),
            ..Default::default()
        };
        let point = |i: usize| Some([i as f32 * 20. + 5., 15.]);
        assert_eq!(view.click_target(&assets, point(0)), None);
        view.inspection = Some(Inspection {
            building: 4,
            business_label: 0,
            demolition_label: 0,
            owned: true,
            owner_name: [0; 96],
            owner_character: None,
            report: openmt2001::business_report::Report {
                summary: vec![],
                income: vec![],
                expenses: vec![openmt2001::business_report::Row {
                    label: 0,
                    value: openmt2001::business_report::Value::Empty,
                }],
                highlight: [0; 3],
            },
            graph: openmt2001::business_report::Graph {
                points: [[0.; 2]; 4],
                rect: [0.; 4],
                plot: [0.; 4],
                domain: [0.; 4],
            },
            base_value: 0.,
            rent_age: 0,
            permissions: openmt2001::business_permissions::Permissions {
                modes: [true; 6],
                reset_management_mode: false,
                trade: Some(openmt2001::business_permissions::Trade::Sell),
                convert: true,
                demolish: true,
            },
            trade_price: None,
            demolition_price: None,
            conversions: (0..100)
                .map(
                    |kind| openmt2001::session::business_operations::Conversion {
                        kind,
                        label: 0,
                        price: 0.,
                    },
                )
                .collect(),
        });
        for i in 0..6 {
            assert_eq!(view.click_target(&assets, point(i)), Some(i));
        }
        for (i, id) in [(7, 7), (8, 8), (9, 100), (10, 101)] {
            assert_eq!(view.click_target(&assets, point(i)), Some(id));
        }
        view.info = 1;
        assert_eq!(
            view.click_target(&assets, point(7)),
            None,
            "hidden detail arrow"
        );
        view.info = 0;
        for mode in [2, 3, 4] {
            view.mode = mode;
            view.selected = Some(0);
            assert_eq!(view.click_target(&assets, point(6)), Some(6));
        }
        view.mode = 3;
        let scrollbar = assets.conversion_scrollbar();
        for (i, b) in ui::slider_arrows(scrollbar, true).into_iter().enumerate() {
            let p = Some([(b[0] + b[2]) / 2., (b[1] + b[3]) / 2.]);
            assert_eq!(view.click_target(&assets, p), Some(200 + i));
        }
        assert_eq!(
            view.click_target(&assets, Some([170., 200.])),
            None,
            "track"
        );
        assert_eq!(
            view.click_target(&assets, Some([30., 110.])),
            None,
            "conversion row"
        );
        view.inspection.as_mut().unwrap().conversions.clear();
        assert_eq!(
            view.click_target(&assets, Some([170., 105.])),
            None,
            "disabled scroll arrow"
        );
        view.inspection.as_mut().unwrap().permissions = Default::default();
        for i in 0..7 {
            assert_eq!(
                view.click_target(&assets, point(i)),
                None,
                "disabled control {i}"
            );
        }
        assert_eq!(view.click_target(&assets, None), None);
    }

    use super::*;
    fn input_fixture() -> (Assets, View) {
        candidate_input_fixture()
    }
    fn center([l, t, r, b]: [f32; 4]) -> Option<[f32; 2]> {
        Some([(l + r) * 0.5, (t + b) * 0.5])
    }
    #[test]
    fn navigation_modes_reset_only_the_retained_selector() {
        for mode in [1, 5] {
            // 0x408880 / 0x408810 reset the selector through an admitted mode
            // button. The candidate-only fixture has no mode hit rectangles.
            let (assets, mut view) = caption_input_fixture();
            view.mode = 3;
            view.info = 1;
            view.detail = 2;
            let point = center(assets.modes[mode]);
            assert_eq!(view.click_target(&assets, point), Some(mode));
            view.mouse(&assets, point, true);
            view.mouse(&assets, point, false);
            assert_eq!(view.navigation, Some(mode));
            assert_eq!(view.mode, 0);
            assert_eq!(view.info, 1);
            assert_eq!(view.detail, 2);
        }
    }
    #[test]
    fn new_selection_keeps_retained_mode_despite_disabled_tab() {
        for permitted in [false, true] {
            let (_, mut view) = input_fixture();
            let mut next = view.inspection.as_ref().unwrap().clone();
            next.building = 9;
            next.permissions.modes[3] = permitted;
            view.mode = 3;
            view.info = 1;
            view.detail = 2;
            view.scroll = 8;
            view.select(Some(9));
            assert!(view.inspection.is_none());
            let (reply, answer) = mpsc::channel();
            view.pending = Some(answer);
            reply.send(Ok(next)).unwrap();
            view.poll();
            assert_eq!(view.mode, 3);
            assert_eq!(view.info, 1);
            assert_eq!(view.detail, 2);
            assert_eq!(view.scroll, 8);
            assert_eq!(view.inspection.as_ref().unwrap().building, 9);
        }
    }
    #[test]
    fn detail_right_acts_on_press_and_left_on_release() {
        let (assets, mut view) = input_fixture();
        let right = center(assets.detail_buttons[1]);
        let left = center(assets.detail_buttons[0]);
        for outside in [false, true] {
            view.detail = 2;
            view.mouse(&assets, right, true);
            assert_eq!(view.detail, 0, "RIGHT wraps on press");
            assert_eq!(view.take_tutorial_control(), Some(37));
            view.pointer(&assets, if outside { None } else { right });
            for _ in 0..12 {
                view.held_update(&assets);
            }
            view.mouse(&assets, if outside { None } else { right }, false);
            assert_eq!(view.detail, 0, "hold and release add nothing");
            assert_eq!(view.take_tutorial_control(), None);
            view.mouse(&assets, left, true);
            view.held_update(&assets);
            assert_eq!(view.detail, 0, "LEFT waits for release");
            assert_eq!(view.take_tutorial_control(), None);
            view.mouse(&assets, if outside { None } else { left }, false);
            assert_eq!(view.detail, if outside { 0 } else { 2 });
            assert_eq!(view.take_tutorial_control(), (!outside).then_some(36));
        }
    }
    #[test]
    fn refurbish_arrows_press_delay_repeat_pause_and_clamp() {
        let (assets, _) = input_fixture();
        let arrows = ui::slider_arrows(assets.conversion_scrollbar(), true);
        for (index, delta) in [(0, -1isize), (1, 1)] {
            let (_, mut view) = input_fixture();
            view.mode = 3;
            view.scroll = 10;
            view.selected = Some(12);
            let point = center(arrows[index]);
            view.mouse(&assets, point, true);
            assert_eq!(view.scroll, (10 + delta) as usize);
            for _ in 1..=10 {
                view.held_update(&assets);
            }
            assert_eq!(view.scroll, (10 + delta) as usize);
            view.pointer(&assets, None);
            for _ in 0..20 {
                view.held_update(&assets);
            }
            assert_eq!(view.scroll, (10 + delta) as usize);
            view.pointer(&assets, point);
            view.held_update(&assets);
            view.held_update(&assets);
            assert_eq!(view.scroll, (10 + 3 * delta) as usize);
            assert_eq!(view.selected, Some(12));
            view.mouse(&assets, point, false);
            view.held_update(&assets);
            assert_eq!(view.scroll, (10 + 3 * delta) as usize);
            view.mouse(&assets, point, true);
            for _ in 0..300 {
                view.held_update(&assets);
            }
            // 4326d0: the final step leaves one empty slot below the last choice.
            let maximum = 50 - assets.conversion_list().unwrap().visible_rows() + 1;
            assert_eq!(view.scroll, if index == 0 { 0 } else { maximum });
            view.mouse(&assets, point, false);
            view.scroll = 10;
            view.mouse(&assets, point, true);
            view.cancel_press();
            for _ in 0..20 {
                view.held_update(&assets);
            }
            assert_eq!(view.scroll, (10 + delta) as usize);
            assert!(!view.captured());
        }
    }
    #[test]
    fn refurbish_arrow_capture_counts_outside_and_repeats_over_either_arrow() {
        let (assets, _) = input_fixture();
        let arrows = ui::slider_arrows(assets.conversion_scrollbar(), true);
        for (index, delta) in [(0, -1isize), (1, 1)] {
            let (_, mut view) = input_fixture();
            view.mode = 3;
            view.scroll = 6;
            view.selected = Some(12);
            let origin = center(arrows[index]);
            let opposite = center(arrows[1 - index]);
            view.mouse(&assets, origin, true);
            assert_eq!(view.scroll, (6 + delta) as usize);
            view.pointer(&assets, None);
            for _ in 0..openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS {
                view.held_update(&assets);
            }
            assert_eq!(view.scroll, (6 + delta) as usize);
            view.pointer(&assets, opposite);
            view.held_update(&assets);
            assert_eq!(view.scroll, (6 + 2 * delta) as usize);
            view.pointer(
                &assets,
                center(ui::slider_track(assets.conversion_scrollbar(), true)),
            );
            view.held_update(&assets);
            assert_eq!(view.scroll, (6 + 2 * delta) as usize);
            view.pointer(&assets, origin);
            view.held_update(&assets);
            assert_eq!(view.scroll, (6 + 3 * delta) as usize);
            view.mouse(&assets, opposite, false);
            view.held_update(&assets);
            assert_eq!(view.scroll, (6 + 3 * delta) as usize);
            assert_eq!(view.selected, Some(12));
        }
    }
    #[test]
    fn refurbish_track_drag_and_candidate_selection_keep_their_input_paths() {
        let (assets, mut view) = input_fixture();
        view.mode = 3;
        let track = ui::slider_track(assets.conversion_scrollbar(), true);
        let point = center(track);
        view.mouse(&assets, point, true);
        assert_eq!(view.scroll, 0);
        view.held_update(&assets);
        assert!(view.scroll > 0);
        let prior = view.scroll;
        view.pointer(&assets, Some([track[0], track[3] + 50.]));
        assert_eq!(view.scroll, prior);
        view.held_update(&assets);
        // 4326d0: the final step leaves one empty slot below the last choice.
        let maximum = 50 - assets.conversion_list().unwrap().visible_rows() + 1;
        assert_eq!(view.scroll, maximum);
        view.mouse(&assets, None, false);
        for _ in 0..20 {
            view.held_update(&assets);
        }
        assert_eq!(view.scroll, maximum);
        view.scroll = 0;
        view.mouse(&assets, Some([20., assets.layout.list_top + 5.]), true);
        assert_eq!(view.selected, None);
        view.held_update(&assets);
        assert_eq!(view.selected, Some(0));
        assert_eq!(view.take_tutorial_producer(), Some((40, 7)));
        view.mouse(&assets, None, false);
        assert_eq!(view.selected, Some(0));
    }
    fn draw_fixture() -> (Assets, View) {
        let (mut assets, mut view) = input_fixture();
        let mut tab = vec![0; 4 + 128 * 44];
        tab[..4].copy_from_slice(&128u32.to_le_bytes());
        for i in 0..128 {
            let at = 4 + i * 44;
            tab[at + 32..at + 36].copy_from_slice(&6i32.to_le_bytes());
            tab[at + 36..at + 40].copy_from_slice(&7i32.to_le_bytes());
        }
        assets.tabs = std::array::from_fn(|_| tab.clone());
        assets.fonts = std::array::from_fn(|_| vec![Surface::solid(), Surface::solid()]);
        assets.title_fonts = vec![Surface::solid(), Surface::solid()];
        assets.title_tab = tab;
        assets.title_backgrounds = vec![Surface::solid()];
        assets.textures = (0..300)
            .map(|i| {
                let mut surface = Surface::solid();
                surface.width = 12;
                surface.height = 18;
                surface.pixels = (i as u32).to_le_bytes().to_vec();
                surface
            })
            .collect();
        assets.detail_arrows = std::array::from_fn(|_| {
            std::array::from_fn(|_| {
                let mut image = Surface::solid();
                image.width = 12;
                image.height = 18;
                image
            })
        });
        assets.strings = vec![Vec::new(); 2300];
        assets.strings[9] = b"Alpha %s Beta %s".iter().map(|b| b - 32).collect();
        for (id, text) in [
            (65, "Alpha"),
            (72, "Beta"),
            (1503, "Gamma"),
            (1504, "Delta"),
        ] {
            assets.strings[id] = text.bytes().map(|b| b - 32).collect();
        }
        assets.color = 0xffffffff;
        assets.palette = (0..19).map(|i| 0xff000000 | ((i + 1) * 0x010307)).collect();
        assets.information = ui::mpp_modes(assets.bounds, [12, 18]).unwrap();
        assets.modes = std::array::from_fn(|i| [-30., i as f32 * 24., -12., i as f32 * 24. + 18.]);
        assets.detail_buttons = [[18., 140., 30., 158.], [160., 140., 172., 158.]];
        view.detail = 1;
        view.inspection.as_mut().unwrap().conversions.clear();
        (assets, view)
    }

    #[test]
    fn detail_heading_band_and_wrapped_glyphs_keep_native_geometry() {
        use openmt2001::business_report::{Row, Value};
        for display in [[640, 480], [800, 600], [1024, 768]] {
            let (mut assets, mut view) = draw_fixture();
            assets.bounds = [10.75, 20.5, 80.75, 300.];
            assets.update_display(display);
            assets.strings[65] = b"Amber Coral Ivory".iter().map(|b| b - 32).collect();
            assets.strings[72] = assets.strings[65].clone();
            assets.strings[3] = vec![1];
            let data = view.inspection.as_mut().unwrap();
            data.report.summary.clear();
            data.report.income = vec![
                Row {
                    label: 3,
                    value: Value::Empty,
                },
                Row {
                    label: 66,
                    value: Value::Empty,
                },
            ];
            data.report.expenses = data.report.income.clone();
            for detail in [1, 2] {
                view.detail = detail;
                let output = assets.surfaces(&view, 0).unwrap();
                let mut band = Surface::solid();
                // Two ten-unit rows put the backing above the following row.
                band.rect([10.75, 173.5, 80.75, 183.5], [assets.palette[17]; 4]);
                assert!(
                    output.iter().any(|s| s.vertices == band.vertices),
                    "full-width band"
                );
                let mut rule = Surface::solid();
                rule.line(
                    [11.75, 195.5],
                    [79.75, 195.5],
                    openmt2001::gameplay_values::panels::REPORT_SUBTOTAL_RULE_COLOR,
                );
                assert!(
                    output.iter().any(|s| s.vertices == rule.vertices),
                    "total after wrapped heading"
                );
                let mut tint = Surface::solid();
                tint.rect([0., 0., 1., 1.], [assets.palette[16]; 4]);
                let glyphs = output
                    .iter()
                    .flat_map(|s| s.vertices.as_chunks::<6>().0.iter())
                    .filter(|q| q[0][3..6] == tint.vertices[0][3..6])
                    .collect::<Vec<_>>();
                assert_eq!(glyphs.len(), 16); // Amber Coral / Ivory, wrap space omitted.
                assert_eq!(&glyphs[0][5][..2], &[12.5, 162.5]);
                assert_eq!(&glyphs[11][5][..2], &[12.5, 172.5]);
                for q in glyphs {
                    assert_eq!(q[1][0] - q[0][0], 6.);
                    assert_eq!(q[0][1] - q[5][1], 7.);
                }
            }
        }
    }

    #[test]
    fn detail_caption_normalizes_the_active_arrow_bank_before_wrapping() {
        for (display, expected, glyphs, first) in [
            ([640, 480], [29.75, 158.5, 147.75, 176.5], 31, [35.5, 159.5]),
            ([800, 600], [37.75, 158.5, 141.75, 181.5], 30, [63.5, 158.5]),
            (
                [1024, 768],
                [47.75, 158.5, 134.75, 186.5],
                30,
                [65.5, 160.5],
            ),
            (
                [1280, 960],
                [29.75, 158.5, 147.75, 176.5],
                31,
                [35.5, 159.5],
            ),
            (
                [1600, 1200],
                [37.75, 158.5, 141.75, 181.5],
                30,
                [63.5, 158.5],
            ),
        ] {
            let (mut assets, mut view) = draw_fixture();
            assets.bounds = [10.75, 20.5, 170.75, 300.];
            assets.detail_arrows = [[12, 18], [21, 29], [35, 45]].map(|size| {
                std::array::from_fn(|_| {
                    let mut image = Surface::solid();
                    [image.width, image.height] = size;
                    image
                })
            });
            assets.update_display(display);
            assert_eq!(assets.detail_caption_bounds(), expected);
            assets.strings[1503] = b"aaaaaaaaaa bbbbbbbbbb cccccccccc"
                .iter()
                .map(|b| b - 32)
                .collect();
            // Use a unique caption colour and no report text.
            assets.color = 0xff123456;
            view.inspection.as_mut().unwrap().report.summary.clear();
            view.inspection.as_mut().unwrap().report.expenses =
                vec![openmt2001::business_report::Row {
                    label: 3,
                    value: openmt2001::business_report::Value::Empty,
                }];
            let output = assets.surfaces(&view, 0).unwrap();
            let mut tint = Surface::solid();
            tint.rect([0., 0., 1., 1.], [assets.color; 4]);
            let actual = output
                .iter()
                .flat_map(|s| s.vertices.as_chunks::<6>().0.iter())
                .filter(|q| q[0][3..6] == tint.vertices[0][3..6])
                .collect::<Vec<_>>();
            assert_eq!(actual.len(), glyphs, "caption rows at {display:?}");
            assert_eq!(&actual[0][5][..2], &first, "caption origin at {display:?}");
            assert!(actual.iter().all(|q| q[1][0] - q[0][0] == 6.));
        }
    }

    #[test]
    fn business_side_icons_use_lit_selection_and_unmodified_art() {
        let (_, mut view) = draw_fixture();
        for display in [[640, 480], [800, 600], [1024, 768]] {
            let (mut assets, _) = draw_fixture();
            assets.update_display(display);
            // Mark the art independently of the draw path's state selection.
            for (slot, tag) in [(0, 71), (1, 72), (2, 73), (3, 74)] {
                let image = openmt2001::gameplay_values::panels::SIDE_BUTTON_IMAGES[slot];
                assets.textures[image] = {
                    let mut image = Surface::solid();
                    image.pixels[0] = tag;
                    image
                };
            }
            for mode in [0, 3] {
                view.mode = mode;
                for (hovered, pressed, other_tag) in [
                    (None, None, 71),
                    (Some(2), None, 73),
                    (Some(2), Some(2), 72),
                ] {
                    view.hovered = hovered;
                    view.pressed = pressed;
                    let output = assets.surfaces(&view, 0).unwrap();
                    for i in 0..6 {
                        let backing = &output[2 + i * 2];
                        let expected = if i == 5 {
                            111
                        } else if i == mode {
                            74
                        } else if i == 2 {
                            other_tag
                        } else {
                            71
                        };
                        assert_eq!(backing.pixels[0], expected, "mode {mode}, button {i}");
                        let icon = &output[3 + i * 2];
                        assert!(icon.vertices.iter().all(|v| v[3..6] == [1.; 3]));
                        assert!(icon.alpha.iter().all(|&alpha| alpha == 255));
                        if i == 2 {
                            assert_eq!(icon.pixels, assets.textures[67].pixels);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn landscape_report_numbers_have_two_decimals() {
        // 407010's size row is volume * 0.1f32; prestige is a promoted f32.
        for (value, expected) in [
            (4. * f64::from(0.1f32), "0.40"),
            (f64::from(3f32), "3.00"),
            (0., "0.00"),
            (0.125, "0.13"),
        ] {
            let text = report_number_glyphs(value)
                .unwrap()
                .into_iter()
                .map(|b| b + 32)
                .collect::<Vec<_>>();
            assert_eq!(text, expected.as_bytes());
        }
    }
    #[test]
    fn information_heading_uses_native_font_color_and_language() {
        assert_eq!(information_heading_style(0), (0, 16, 30));
        assert_eq!(information_heading_style(1), (0, 16, 1405));
    }
    #[test]
    #[ignore = "original Main41e40f/407b07 constructor and icon oracle"]
    fn original_business_information_layout() {
        let bytes = fs::read(openmt2001::fixtures::path("NATIVE_MAIN_INFORMATION_LAYOUT")).unwrap();
        assert_eq!(&bytes[..8], b"MTMAINIF");
        let mut words = bytes[8..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_le_bytes(*b));
        assert_eq!(words.next(), Some(9));
        // The tool executes both original constructor/icon paths under037f.
        for _ in 0..9 {
            let bounds = std::array::from_fn(|_| f32::from_bits(words.next().unwrap()));
            let dimensions = std::array::from_fn(|_| words.next().unwrap());
            let layout = ui::mpp_modes(bounds, dimensions).unwrap();
            assert_eq!(words.next(), Some(6)); //five buttons, then header
            for rect in layout.buttons[..5]
                .iter()
                .chain(std::iter::once(&layout.header))
            {
                for value in rect {
                    assert_eq!(value.to_bits(), words.next().unwrap());
                }
            }
            for button in &layout.buttons[..2] {
                for value in ui::mpp_icon(*button).unwrap() {
                    assert_eq!(value.to_bits(), words.next().unwrap());
                }
            }
        }
        assert_eq!(words.next(), None);
    }
    #[test]
    #[ignore = "original building constructor and panel assets"]
    fn original_building_resources() {
        let (assets, exe) = original_assets();
        let bytes = fs::read(openmt2001::fixtures::path("NATIVE_BUILDING_PANEL_LAYOUT")).unwrap();
        assert_eq!(&bytes[..8], b"MTBLAY01");
        let mut words = bytes[8..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|v| u32::from_le_bytes(*v));
        assert_eq!(words.next(), Some(0x37f));
        for _ in 0..words.next().unwrap() {
            let bounds = std::array::from_fn(|_| f32::from_bits(words.next().unwrap()));
            let dims = std::array::from_fn(|_| words.next().unwrap());
            let _arrows = [words.next().unwrap(), words.next().unwrap()];
            let l = Layout::new(bounds, dims);
            for rect in [
                l.action,
                l.action,
                l.action,
                l.description,
                l.description,
                l.quote,
                l.quote,
            ] {
                for v in rect {
                    assert_eq!(v.to_bits(), words.next().unwrap());
                }
            }
        }
        assert_eq!(words.next(), None);
        let mut owner = [0; 96];
        owner[..6].copy_from_slice(b"Justin");
        let mut state = View {
            building: Some(0),
            inspection: Some(Inspection {
                building: 0,
                business_label: 128,
                demolition_label: 128,
                owned: true,
                owner_name: owner,
                owner_character: Some(0),
                permissions: openmt2001::business_permissions::Permissions {
                    modes: [true; 6],
                    reset_management_mode: false,
                    trade: Some(openmt2001::business_permissions::Trade::Sell),
                    convert: true,
                    demolish: true,
                },
                graph: openmt2001::business_report::graph(
                    &[0; 544],
                    [0, 0],
                    assets.bounds,
                    &PeImage::parse(&exe).unwrap(),
                )
                .unwrap(),
                report: openmt2001::business_report::Report {
                    summary: vec![],
                    income: vec![],
                    expenses: vec![],
                    highlight: [0; 3],
                },
                base_value: 2500.,
                rent_age: 85,
                trade_price: Some(2222.25),
                demolition_price: Some(500.),
                conversions: vec![crate::business_operations::Conversion {
                    kind: 0,
                    label: 128,
                    price: 750.,
                }],
            }),
            ..Default::default()
        };
        #[cfg(feature = "capture")]
        if let Ok(path) = std::env::var("OPENMT2001_BUILDING_PANEL_CAPTURE") {
            let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
            if cfg!(windows) {
                desc.backends = wgpu::Backends::DX12;
            }
            let renderer = pollster::block_on(Renderer::new(desc)).unwrap();
            for (mode, info) in [(0, 0), (0, 1), (2, 0), (3, 0), (4, 0)] {
                state.mode = mode;
                state.info = info;
                let panel = assets.prepare(&renderer, &state, 128).unwrap();
                crate::capture_test::capture_standalone(
                    &renderer,
                    &panel,
                    &format!("{path}-{mode}-{info}.png"),
                );
            }
        }
        state.mode = 2;
        let r = assets.layout.action;
        let p = Some([(r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5]);
        state.mouse(&assets, p, true);
        state.mouse(&assets, p, false);
        assert!(matches!(
            state.action,
            Some(openmt2001::business_controls::Action::Trade)
        ));
        state.mode = 0;
        for info in [1, 0] {
            let rect = assets.information.buttons[info];
            let point = Some([(rect[0] + rect[2]) * 0.5, (rect[1] + rect[3]) * 0.5]);
            assert_eq!(
                state.tutorial_control_at(&assets, point),
                Some(15 + info as u32)
            );
            state.mouse(&assets, point, true);
            assert!(state.tutorial_control_pressed());
            assert_eq!(state.take_tutorial_control(), None);
            state.mouse(&assets, point, false);
            assert_eq!(state.info, info);
            assert_eq!(state.mode, 0);
            assert_eq!(state.take_tutorial_control(), Some(15 + info as u32));
        }
        let rect = assets.information.buttons[1];
        state.mouse(
            &assets,
            Some([(rect[0] + rect[2]) * 0.5, (rect[1] + rect[3]) * 0.5]),
            true,
        );
        state.mouse(&assets, Some([600., 450.]), false);
        assert!(!state.tutorial_control_pressed());
        assert_eq!(state.info, 0);
        assert_eq!(state.take_tutorial_control(), None);
    }
}

// Shared only by these two supplied component fixtures; no production API.
#[cfg(test)]
pub(crate) mod facing_fixture {
    use super::*;
    use std::path::PathBuf;
    pub struct Inputs {
        pub directory: Vec<u8>,
        pub archive: Vec<u8>,
        pub executable: Vec<u8>,
        pub installer: PathBuf,
        pub strings: Vec<Vec<u8>>,
    }
    fn guard(bytes: &[u8], expected: &str) {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut child = Command::new("sha256sum")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("fixture SHA guards need sha256sum");
        child.stdin.take().unwrap().write_all(bytes).unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(result.status.success());
        assert_eq!(
            std::str::from_utf8(&result.stdout)
                .unwrap()
                .split_whitespace()
                .next(),
            Some(expected)
        );
    }
    pub fn same(a: &Surface, b: &Surface) {
        assert_eq!(a.vertices, b.vertices);
        assert_eq!(a.alpha, b.alpha);
        assert_eq!((a.width, a.height), (b.width, b.height));
        assert_eq!(a.pixels, b.pixels);
        assert!(matches!(
            a.draw().mode,
            openmt2001::render::SurfaceMode::Overlay
        ));
    }
    fn area(positions: &[[f32; 3]], ids: [usize; 3]) -> f64 {
        let [a, b, c] = ids.map(|id| [f64::from(positions[id][0]), -f64::from(positions[id][1])]);
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    }
    #[test]
    fn own_pose_oracle_distinguishes_reversed_and_degenerate_faces() {
        let p = [[0., 0., 7.], [0., -2., 7.], [3., -2., 7.], [1.5, -1., 7.]];
        assert_eq!(area(&p, [0, 1, 2]), -6.);
        assert_eq!(area(&p, [0, 2, 1]), 6.);
        assert_eq!(area(&p, [0, 3, 2]), 0.);
        assert_eq!(area(&p, [0, 0, 1]), 0.);
        assert_eq!(area(&p.map(|[x, y, z]| [x, -y, z]), [0, 1, 2]), 6.);
        assert_eq!(
            area(&p.map(|[x, y, _]| [x + 10., y - 8., -99.]), [0, 1, 2]),
            -6.
        );
    }
    impl Inputs {
        pub fn read() -> Self {
            let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
            let directory = read("OPENMT2001_ARCHIVE_DIR");
            guard(
                &directory,
                "8ecb0d18a3896eba61db9ff6edc10869a84a64229169b52f0f7d981b81980d52",
            );
            let archive = read("OPENMT2001_ARCHIVE_BIN");
            let executable = read("OPENMT2001_EXE");
            guard(
                &executable,
                "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
            );
            let parameter = openmt2001::fixtures::path("PARAMETERS");
            let installer = parameter.parent().unwrap().parent().unwrap().to_path_buf();
            guard(
                &fs::read(installer.join("Standard/fonts/tahoma12bldnoantip.tab")).unwrap(),
                "03b9924e83bb7a8c650bd58c87bcb3d669dcdf0198bb240e5f964d434d8c62be",
            );
            guard(
                &fs::read(installer.join("Standard/fonts/tahoma10bldnoantip.tab")).unwrap(),
                "7df258462744a70bce18516dd6d79239cd0fd434c7e100ce4ef8ad399d36c644",
            );
            guard(
                &fs::read(installer.join("Standard/fonts/tahoma11noantip.tab")).unwrap(),
                "0bb10874f0ccac54cb6bfba360aecb713c870d9b74325beb36404a0b683f1976",
            );
            guard(
                &fs::read(installer.join("Standard/fonts/cust640p.tab")).unwrap(),
                "082d6a0488289a0926ee3b2e279882a03c31922e6f1ec6aa75e56a6ffc1d72d5",
            );
            guard(
                &fs::read(installer.join("Standard/fonts/board/usa/tycoon.off")).unwrap(),
                "0cb07d00caba4717e0ae7ee5a757ce9e2a18eb3b3013d5812e9da485a1090f3a",
            );
            guard(
                &fs::read(installer.join("Standard/fonts/board/usa/tycoon.bin")).unwrap(),
                "42696b634f2b7517a645516317341cf40ed2d25efe6931e033f65c527a3d28e1",
            );
            guard(
                &fs::read(installer.join("scripts/DEFAULT/commoditysettings.lua")).unwrap(),
                "9dc3e30cf2fca8743611e5a0c6f2f88de51b97b584d9ad65ba6c51573500cdde",
            );
            let executable_path = openmt2001::fixtures::path("EXE");
            let language = openmt2001::fixtures::optional("FACING_LANGUAGE").unwrap_or_else(|| {
                executable_path
                    .parent()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .join("US/language/usa")
            });
            let offsets = fs::read(language.join("tycoon.off")).unwrap();
            let bytes = fs::read(language.join("tycoon.bin")).unwrap();
            guard(
                &offsets,
                "54a2c8adf44e37138bcaf36bf9c9218e0543880e308a0b9cc9a883ee98265b4d",
            );
            guard(
                &bytes,
                "4d5e302035f3579d2c0cb8cd35a58abae5ea6d8159e6c3661bef091fedff6c38",
            );
            let mut at = 0;
            let raw = offsets
                .as_chunks::<2>()
                .0
                .iter()
                .map(|n| {
                    let end = at + u16::from_le_bytes(*n) as usize;
                    let row = &bytes[at..end];
                    at = end;
                    row
                })
                .collect::<Vec<_>>();
            assert_eq!(at, bytes.len());
            let strings = crate::tooltip::localized_strings(&installer, &raw).unwrap();
            let result = Self {
                directory,
                archive,
                executable,
                installer,
                strings,
            };
            for (name, hash) in [
                (
                    "gamedata2/brand_new_panels/main_panel_v2.tm",
                    "b405f1b5146fdc6ea76a13984a7cd97f54c13ce41cb26f752c4ffec62549eab1",
                ),
                (
                    "1New_Maya_grey_border.tt",
                    "31a3aafc028c5b3798eb8fb8eca314c1f2cf4e88b0fd3af3204d9c004396cd9f",
                ),
                (
                    "gamedata2/GenericTextures640/textures.gtd",
                    "10a278bd4ed76076f5b517069f1c8a96ddc7a8b3bb282ff8998842fa8beb88f4",
                ),
                (
                    "gamedata2/font640/textures.gtd",
                    "21ed8e328fc95d98eb8cf6f99927d2dc28bd7b3bd309b67bbfbbec52f9be5912",
                ),
            ] {
                guard(result.payload(name), hash);
            }
            result
        }
        pub fn index(&self) -> ArchiveIndex {
            ArchiveIndex::parse(&self.directory, self.archive.len() as u64).unwrap()
        }
        pub fn payload(&self, name: &str) -> &[u8] {
            let index = self.index();
            let e = index.find(name).unwrap();
            &self.archive[e.offset as usize..(e.offset + e.length) as usize]
        }
        pub fn open_borders(&self, actual: &[Surface]) -> Vec<openmt2001::ui_mesh::Region> {
            assert_eq!(
                actual.len(),
                9,
                "only nine front-facing borders, in source order"
            );
            let mesh =
                CachedMesh::parse(self.payload("gamedata2/brand_new_panels/main_panel_v2.tm"))
                    .unwrap();
            assert_eq!(
                (mesh.vertex_count, mesh.parts.len(), mesh.frames),
                (196, 49, 10)
            );
            let p = mesh.positions(9).unwrap();
            let uv = mesh.uvs();
            let regions = openmt2001::ui_mesh::regions(&mesh, 9).unwrap();
            assert_eq!(regions.len(), 49);
            assert_eq!(
                regions.iter().map(|r| r.part).collect::<Vec<_>>(),
                (0..49).collect::<Vec<_>>()
            );
            let (_, bounds) = ui::panel_frame_base(
                &self.index(),
                &self.archive,
                "gamedata2/brand_new_panels/main_panel_v2.tm",
                &(0..9).collect::<Vec<_>>(),
                9,
            )
            .unwrap();
            for (i, r) in regions.iter().enumerate() {
                let ids = mesh.parts[r.part].vertex_indices().collect::<Vec<_>>();
                let expected = [
                    ids.iter().map(|&j| p[j][0]).fold(f32::INFINITY, f32::min),
                    ids.iter().map(|&j| -p[j][1]).fold(f32::INFINITY, f32::min),
                    ids.iter()
                        .map(|&j| p[j][0])
                        .fold(f32::NEG_INFINITY, f32::max),
                    ids.iter()
                        .map(|&j| -p[j][1])
                        .fold(f32::NEG_INFINITY, f32::max),
                ];
                assert_eq!(r.bounds, expected);
                assert_eq!(bounds[i], expected);
            }
            let mut counts = [0usize; 2];
            for (i, part) in mesh.parts[..12].iter().enumerate() {
                let ids = part.vertex_indices().collect::<Vec<_>>();
                for t in ids.as_chunks::<3>().0 {
                    let a = area(&p, *t);
                    assert!(a.is_finite() && a != 0.);
                    if i < 9 {
                        assert!(a < 0.);
                        counts[0] += 1;
                    } else {
                        assert!(a > 0.);
                        counts[1] += 1;
                    }
                }
                let tex =
                    TextureSet::parse(self.payload(mesh.texture_names[part.texture as usize]))
                        .unwrap();
                if i < 9 {
                    let mut expected = Surface::from_cached_texture(&tex.textures[0]);
                    for j in ids {
                        expected
                            .vertices
                            .push([p[j][0], -p[j][1], 0.5, 1., 1., 1., uv[j][0], uv[j][1]]);
                        expected.alpha.push(255);
                    }
                    same(&actual[i], &expected);
                } else {
                    assert!(
                        tex.textures[0]
                            .texels
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .all(|&p| p == [0, 0, 0, 137])
                    );
                }
            }
            assert_eq!(counts, [18, 6]);
            for (i, name) in [
                (9, "P_MAIN_MAIN_WINDOW"),
                (10, "P_MAIN_VERTCAL_BAR_BACKING"),
                (11, "P_MAIN_TITLE_AREA_BACKING"),
            ] {
                assert_eq!(regions[i].name, name);
            }
            regions
        }
    }
    #[test]
    #[ignore = "SHA-pinned supplied mesh/material/PE/font/language assets; CPU component only"]
    fn supplied_business_constructor_keeps_front_borders_and_all_owner_palettes() {
        let f = Inputs::read();
        let index = f.index();
        let strings = f.strings.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let assets =
            Assets::load(&index, &f.archive, &f.installer, &strings, &f.executable).unwrap();
        let regions = f.open_borders(&assets.base);
        assert_eq!(assets.bounds, regions[9].bounds);
        let mesh =
            CachedMesh::parse(f.payload("gamedata2/brand_new_panels/main_panel_v2.tm")).unwrap();
        let image = PeImage::parse(&f.executable).unwrap();
        assert_eq!(assets.title_backgrounds.len(), 11);
        for (i, actual) in assets.title_backgrounds.iter().enumerate() {
            let colors = if i == 0 {
                [0xff808080, 0xff808080, 0x55808080, 0x55808080]
            } else {
                let c = u32::from_le_bytes(
                    image
                        .at(0x541af0 + (i as u32 - 1) * 40, 4)
                        .unwrap()
                        .try_into()
                        .unwrap(),
                );
                let faded = (c & 0x00ff_ffff) | (((c >> 24) / 3) << 24);
                [c, c, faded, faded]
            };
            same(
                actual,
                &ui::mpp_background_title(&mesh, 9, &image, Some(colors)).unwrap(),
            );
        }
    }
    #[cfg(feature = "capture")]
    pub fn capture(surfaces: &[Surface], path: &str) {
        let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            d.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(d)).unwrap();
        let view = [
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
            -1.,
            1.,
            0.,
            1.,
        ];
        let mut checker = Surface::solid();
        for row in 0..15 {
            for col in 0..20 {
                let c = if (row + col) % 2 == 0 {
                    0xfff04020
                } else {
                    0xff1040e0
                };
                checker.rect(
                    [
                        col as f32 * 32.,
                        row as f32 * 32.,
                        (col + 1) as f32 * 32.,
                        (row + 1) as f32 * 32.,
                    ],
                    [c; 4],
                );
            }
        }
        let underlay = renderer.prepare(&[checker.draw()], view, None).unwrap();
        let panel = renderer
            .prepare(
                &surfaces.iter().map(Surface::draw).collect::<Vec<_>>(),
                view,
                None,
            )
            .unwrap();
        crate::capture_test::capture_overlay(&renderer, &underlay, &panel, path);
    }
}

#[cfg(test)]
#[path = "business_action_tests.rs"]
mod action_tests;

// Inert resources for CPU input routing; never rendered or played.
#[cfg(any(test, feature = "test-support"))]
impl Assets {
    pub fn mouse_admission_test_fixture() -> Self {
        let mut assets = Self::routing_test_fixture();
        assets.bounds = [0., 0., 196., 300.];
        assets.modes = std::array::from_fn(|i| {
            let left = 8. + i as f32 * 28.;
            [left, 10., left + 20., 25.]
        });
        assets.information.buttons[..2]
            .copy_from_slice(&[[8., 35., 28., 48.], [36., 35., 56., 48.]]);
        assets.detail_buttons = [[8., 55., 28., 68.], [36., 55., 56., 68.]];
        assets.layout.action = [100., 75., 170., 90.];
        assets.layout.list_top = 100.;
        assets.tabs[0] = ui::synthetic_text_font(5, 8);
        assets.strings = vec![vec![]; 2250];
        assets.strings[7] = b"Test Shop".iter().map(|b| b - 32).collect();
        assets.report_line_height = 10;
        assets
    }
    pub fn routing_test_fixture() -> Self {
        Self {
            base: Default::default(),
            title_backgrounds: Default::default(),
            textures: Default::default(),
            fonts: std::array::from_fn(|_| Default::default()),
            tabs: std::array::from_fn(|_| Default::default()),
            title_fonts: Default::default(),
            title_tab: Default::default(),
            strings: Default::default(),
            modes: std::array::from_fn(|_| std::array::from_fn(|_| Default::default())),
            bounds: std::array::from_fn(|_| Default::default()),
            title_text_bounds: std::array::from_fn(|_| Default::default()),
            layout: Layout::new([0.; 4], [0; 2]),
            detail_buttons: std::array::from_fn(|_| std::array::from_fn(|_| Default::default())),
            information: ui::MppModes {
                buttons: [[0.; 4]; 6],
                icons: [[0.; 4]; 4],
                header: [0.; 4],
            },
            color: Default::default(),
            palette: Default::default(),
            report_line_height: Default::default(),
            action_buttons: std::array::from_fn(|_| {
                std::array::from_fn(|_| crate::ui::Surface::solid())
            }),
            display: [640, 480],
            detail_arrows: std::array::from_fn(|_| {
                std::array::from_fn(|_| crate::ui::Surface::solid())
            }),
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
pub fn candidate_input_fixture() -> (Assets, View) {
    let bounds = [0., 0., 196., 320.];
    let mut tab = ui::synthetic_text_font(0, 8);
    let at = 4 + usize::from(b'W' - 32) * 44 + 36;
    tab[at..at + 4].copy_from_slice(&8i32.to_le_bytes());
    let assets = Assets {
        base: vec![],
        title_backgrounds: vec![],
        textures: vec![],
        action_buttons: std::array::from_fn(|_| std::array::from_fn(|_| Surface::solid())),
        detail_arrows: std::array::from_fn(|_| std::array::from_fn(|_| Surface::solid())),
        display: [640, 480],
        fonts: Default::default(),
        tabs: [tab, vec![], vec![]],
        title_fonts: vec![],
        title_tab: vec![],
        strings: vec![vec![]; 2245],
        modes: [[-10.; 4]; 6],
        bounds,
        title_text_bounds: bounds,
        layout: Layout::new(bounds, [20, 10]),
        detail_buttons: [[20., 140., 30., 150.], [160., 140., 170., 150.]],
        information: ui::MppModes {
            buttons: [[-10.; 4]; 6],
            icons: [[-10.; 4]; 4],
            header: bounds,
        },
        color: 0,
        palette: vec![],
        report_line_height: 10,
    };
    let view = View {
        building: Some(0),
        inspection: Some(Inspection {
            building: 0,
            business_label: 0,
            demolition_label: 0,
            owned: true,
            owner_name: [0; 96],
            owner_character: Some(0),
            report: openmt2001::business_report::Report {
                summary: vec![],
                income: vec![],
                expenses: vec![openmt2001::business_report::Row {
                    label: 0,
                    value: openmt2001::business_report::Value::Empty,
                }],
                highlight: [0; 3],
            },
            graph: openmt2001::business_report::Graph {
                points: [[0.; 2]; 4],
                rect: bounds,
                plot: bounds,
                domain: [0., 0., 1., 1.],
            },
            base_value: 0.,
            rent_age: 0,
            permissions: openmt2001::business_permissions::Permissions {
                modes: [true; 6],
                reset_management_mode: false,
                trade: None,
                convert: true,
                demolish: true,
            },
            trade_price: None,
            demolition_price: None,
            conversions: (0..50)
                .map(|kind| crate::business_operations::Conversion {
                    kind,
                    label: kind,
                    price: 0.,
                })
                .collect(),
        }),
        ..Default::default()
    };
    (assets, view)
}

#[cfg(any(test, feature = "test-support"))]
pub fn wrapped_candidate_input_fixture() -> (Assets, View) {
    let (mut assets, mut view) = candidate_input_fixture();
    assets.bounds = [0., 0., 100., 140.];
    assets.layout = Layout::new(assets.bounds, [20, 10]);
    assets.tabs[0] = ui::synthetic_text_font(6, 8);
    assets.strings[0] = "Amber Birch Cedar Dogwood Elm"
        .bytes()
        .map(|b| b - 32)
        .collect();
    let data = view.inspection.as_mut().unwrap();
    data.conversions.truncate(8);
    for conversion in &mut data.conversions {
        conversion.label = 0;
    }
    (assets, view)
}

#[cfg(any(test, feature = "test-support"))]
pub fn caption_input_fixture() -> (Assets, View) {
    let (mut assets, mut view) = candidate_input_fixture();
    assets.modes = std::array::from_fn(|i| [10., 30. + i as f32 * 25., 30., 50. + i as f32 * 25.]);
    assets.information.buttons[0] = [80., 200., 100., 220.];
    assets.information.buttons[1] = [110., 200., 130., 220.];
    view.mode = 0;
    (assets, view)
}
