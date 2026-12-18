//! Host presentation of the original four planning stages. All quotes,
//! affordability and placements are checked again by the authoritative worker.
#[path = "intro/planner_input.rs"]
mod input;
use crate::{
    build_panel::{self, Context, Request, Styles},
    fresh_city::BuildInspection,
    ui::{self, Surface},
};
use openmt2001::content_path::ContentPath as _;
use openmt2001::{
    archive::ArchiveIndex,
    render::{PreparedScene, Renderer},
    render_scene::{self, OriginalAssets},
    texture::TextureSet,
};
use std::{fs, path::Path, sync::mpsc};

#[cfg(test)]
#[path = "build_view/era_tests.rs"]
mod era_tests;

pub struct Assets {
    base: Vec<Surface>,
    textures: Vec<Surface>,
    fonts: [Vec<Surface>; 4],
    tabs: [Vec<u8>; 4],
    strings: Vec<Vec<u8>>,
    styles: Vec<Styles>,
    order: [u32; 45],
    block_titles: [Option<u32>; 52],
    title_bounds: [f32; 4],
    special_residential_groups: [[i32; 4]; 52],
    text_colors: [u32; 17],
    pub entry_bounds: [f32; 4],
    input_bounds: [f32; 4],
}
const CANCEL: [f32; 4] = [118.8038, 264.6, 178.8038, 288.6];
const ACCEPT: [f32; 4] = [40.4, 264.6, 100.4, 288.6];
// 4216ef -> 422d30 creates a ProfileEntryListView below the first heading.
// Its reset (42df90) uses font3 with a two-pixel gap: 9 + 2 = 11 native
// pixels (17.6 at 1024x768). These are independent of completed-stage captions.
const TYPE_LIST: [f32; 4] = [30.4, 43.6, 188.8038, 78.6];
const TYPE_ROW_HEIGHT: f32 = 11.;
fn type_row_bounds(row: usize) -> [f32; 4] {
    let top = TYPE_LIST[1] + row as f32 * TYPE_ROW_HEIGHT;
    [TYPE_LIST[0], top, TYPE_LIST[2], top + TYPE_ROW_HEIGHT]
}
fn type_text_bounds(row: usize) -> [f32; 4] {
    // 42e000 insets by (2,1); 4406a0 adds 2 to the retained -1 X
    // offset and truncates the origin before the full-size glyph draw.
    [33., 44. + row as f32 * TYPE_ROW_HEIGHT, 186.8, TYPE_LIST[3]]
}
fn visible_types(context: &Context) -> impl Iterator<Item = usize> {
    let landlord =
        context.category_record[5] != 0 && context.category_record[5] == context.current_owner;
    let active = |id| context.catalog.row(id).is_some_and(|row| row[0x30] != 0);
    // 423354..42335f compares 445ca0's block-landlord account with the
    // current player account. Owners always get Retail/Residential and get
    // Landscape only while catalog row44 is active (423385). Non-owners get
    // Retail and, when row42 is active (423397), Residential; never Landscape.
    [
        Some(0),
        (landlord || active(42)).then_some(1),
        (landlord && active(44)).then_some(2),
    ]
    .into_iter()
    .flatten()
}
const QUALITY: [[f32; 4]; 3] = [
    [40.4, 170.6, 56.4, 186.6],
    [90.4, 170.6, 106.4, 186.6],
    [140.4, 170.6, 156.4, 186.6],
];
const FLOOR_SLIDER: [f32; 4] = [30., 142., 188., 158.];
const STYLE_SLIDER: [f32; 4] = [30., 200., 188., 216.];
const STEPS: [[f32; 4]; 4] = [
    [5.6, 25.6, 28.8, 48.8],
    [5.6, 54.6, 28.8, 77.8],
    [5.6, 81.2, 28.8, 104.4],
    [5.6, 109.4, 28.8, 132.6],
];
// Native 420f20 constructor text-widget rectangles. The captions sit below
// their stage-circle tops; using STEPS[i][1] shifts every caption upward.
const STEP_TITLES: [[f32; 4]; 4] = [
    [30.4, 29.6, 188.8038, 43.6],
    [30.4, 57.6, 188.8038, 71.6],
    [30.4, 85.6, 188.8038, 99.6],
    [30.4, 113.6, 188.8038, 127.6],
];
const STEP_CHOICES: [[f32; 4]; 3] = [
    [30.4, 43.6, 188.8038, 57.6],
    [30.4, 71.6, 188.8038, 85.6],
    [30.4, 99.6, 188.8038, 113.6],
];
const STEP_BACK: [[f32; 4]; 3] = [
    [168.8038, 45., 180.8038, 58.],
    [168.8038, 73., 180.8038, 85.],
    [168.8038, 101., 180.8038, 113.],
];
// 42311b/423124 sets both rich-text styles' interline gap to 2. Layout
// 4406c1..4406d8 adds that to font3's 9px height; 440540 truncates the
// list height / pitch for its capacity. The 91px list holds eight whole rows.
const BUSINESS_ROW_TOP: f32 = 74.;
const BUSINESS_ROW_HEIGHT: f32 = 11.;
const BUSINESS_LIST: [f32; 4] = [30.4, 71.6, 172.8038, 162.6];
const BUSINESS_ROWS: usize = ((BUSINESS_LIST[3] - BUSINESS_LIST[1]) / BUSINESS_ROW_HEIGHT) as usize;
const BUSINESS_SCROLL: [f32; 4] = [172., 71., 188., 166.];
const BUSINESS_UP: [f32; 4] = [172., 71., 188., 87.];
const BUSINESS_DOWN: [f32; 4] = [172., 150., 188., 166.];
// Native 42e4ac/42e4b5 selects font3 and cyan index9 for the Provides list.
const PROVIDES_TEXT_COLOR_INDEX: usize = 9;
fn provides_row_bounds(row: usize) -> [f32; 4] {
    // 42e000 insets the list by (2,1); style0 adds 2 to the retained -1
    // horizontal offset. 4419f0 truncates the origin and advances by font3's
    // nine-pixel line height without shrinking the glyphs.
    [33., 178. + row as f32 * 9., 186.8, 250.6]
}
fn business_row(point: [f32; 2]) -> Option<usize> {
    if !hit(BUSINESS_LIST, point) {
        return None;
    }
    // Native42f640 subtracts the list's3px glyph inset before FTOL;
    // the top inset still picks row0 because FTOL truncates toward zero.
    let row = ((point[1] - BUSINESS_LIST[1] - 3.) / BUSINESS_ROW_HEIGHT).trunc() as i32;
    (0..BUSINESS_ROWS as i32)
        .contains(&row)
        .then_some(row as usize)
}
#[cfg(test)]
pub(super) fn business_row_points() -> impl ExactSizeIterator<Item = [i32; 2]> {
    // Center each whole row using the same inset and pitch as 42f640's
    // hit test. State::pointer takes twice the 640x480 UI coordinates.
    (0..BUSINESS_ROWS).map(|row| {
        [
            (BUSINESS_LIST[0] + BUSINESS_LIST[2]) as i32,
            ((BUSINESS_LIST[1] + 3. + (row as f32 + 0.5) * BUSINESS_ROW_HEIGHT) * 2.) as i32,
        ]
    })
}
fn business_selection(row: usize) -> ([f32; 4], u32) {
    // Original430c58/430deb:3px margin, one-pixel inset on lower edge.
    let top = BUSINESS_LIST[1] + 4. + row as f32 * BUSINESS_ROW_HEIGHT;
    (
        [
            BUSINESS_LIST[0],
            top,
            BUSINESS_LIST[2] - 1.,
            top + BUSINESS_ROW_HEIGHT - 1.,
        ],
        0xff288be1,
    )
}
fn business_heading_band(row: BusinessRow, visible: usize) -> Option<([f32; 4], u32)> {
    if !matches!(row, BusinessRow::Heading(_)) {
        return None;
    }
    // 430e60..430f59 fills the preceding style1 heading when style2 begins.
    // It uses palette 5362cc, the same solid green as the step headings.
    // 430ef2/430f22 anchors its ten-pixel band to the following row's
    // three-pixel inset, so the live gap moves even the first band's top.
    let offset = 3. + (visible + 1) as f32 * BUSINESS_ROW_HEIGHT;
    // Keep each edge's integer offset together before adding the list origin;
    // rounding the bottom first can shift the top by one float ULP.
    let top = BUSINESS_LIST[1] + (offset - 10.);
    let bottom = BUSINESS_LIST[1] + offset;
    Some((
        [BUSINESS_LIST[0], top, BUSINESS_LIST[2], bottom],
        0xff01762f,
    ))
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
pub struct PreviewFiles<'a> {
    pub build_file: &'a [u8],
    pub executable: &'a [u8],
    pub directory: &'a [u8],
    pub archive: &'a [u8],
    pub suncols: &'a [u8],
    pub phase: u32,
}
/// Dragged base-plate size, formatted with the original "%d x %d" (0x534ec8).
fn plate_size_label([x0, y0, x1, y1]: [i32; 4]) -> String {
    format!("{} x {}", x1 - x0 + 1, y1 - y0 + 1)
}
/// The base-plate drag's start and current lot cells (original 0x920c94 and
/// 0x920c98). Step 3 opens with both at cell 0 (0x423a2a), so its size row
/// reads "1 x 1". A press sets both and holding the button moves the current
/// cell (0x4c372b/0x4c3730). The planner rewrites the row from these cells on
/// every message while step 3 is open (0x4247f4 -> 0x424350). A release
/// leaves them alone, so an illegal release keeps the last size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PlateCells {
    first: u8,
    last: u8,
}
impl PlateCells {
    fn press(&mut self, cell: u8) {
        *self = Self {
            first: cell,
            last: cell,
        };
    }
    fn track(&mut self, cell: u8) {
        self.last = cell;
    }
    /// The cells' x-major rectangle, normalized as 0x424350 does.
    fn rectangle(self) -> [i32; 4] {
        let [a, b] = [self.first, self.last].map(|cell| [i32::from(cell / 7), i32::from(cell % 7)]);
        [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[0].max(b[0]),
            a[1].max(b[1]),
        ]
    }
    fn label(self) -> String {
        plate_size_label(self.rectangle())
    }
}
fn hit(rect: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= rect[0] && p[0] <= rect[2] && p[1] >= rect[1] && p[1] <= rect[3]
}
// 42346c..42347d uses the same base+3 caption as the block panel.
fn block_title_id(base: u32) -> u32 {
    base + 3
}
fn type_text(kind: u32) -> u32 {
    [860, 859, 861][kind as usize]
}
// Native 420f20 assigns index16 via 440ad0 to stage titles and the
// adjustment/cost captions, including Provides at 421a1f. Selected values
// retain index0; the Provides list has its own cyan treatment.
fn planner_text_color_index(text_id: u32) -> usize {
    match text_id {
        1512..=1516 | 1518 | 1520..=1523 => 16,
        _ => 0,
    }
}
fn word(row: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(row[at..at + 4].try_into().unwrap())
}
fn rect(surface: &mut Surface, [l, t, r, b]: [f32; 4], color: u32) {
    surface.quad(
        [[l, t], [l, b], [r, b], [r, t]],
        [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
        [color; 4],
    );
}
impl Assets {
    pub(crate) fn apply_board(
        &mut self,
        board: &openmt2001::packed_language::PackedLanguage,
    ) -> Result<(), String> {
        crate::board_selection::overlay(&mut self.strings, board)
    }

    #[allow(dead_code)]
    pub fn load(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        strings: &[&[u8]],
        exe: &[u8],
    ) -> Result<Self, String> {
        let image = openmt2001::pe::PeImage::parse(exe)?;
        Self::load_with_image(index, archive, installer, strings, &image)
    }

    pub fn load_with_image(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        strings: &[&[u8]],
        image: &openmt2001::pe::PeImage<'_>,
    ) -> Result<Self, String> {
        let name = "gamedata2/brand_new_panels/main_panel_v2.tm";
        let (mut base, regions) =
            ui::panel_frame_base(index, archive, name, &(0..9).collect::<Vec<_>>(), 9)?;
        let payload = |name: &str| -> Result<&[u8], String> {
            let entry = index
                .find(name)
                .ok_or_else(|| format!("Missing planning asset {name}"))?;
            archive
                .get(entry.offset as usize..(entry.offset + entry.length) as usize)
                .ok_or("Planning asset bounds".into())
        };
        let mesh = openmt2001::mesh::CachedMesh::parse(payload(name)?)?;
        // 423409..423459 replaces the shared grey backing with the block colour.
        base.push(ui::mpp_background_title(&mesh, 9, image, Some([0; 4]))?);
        let title_bounds = openmt2001::ui_mesh::regions(&mesh, 9)?
            .into_iter()
            .find(|region| region.name == "P_MAIN_TITLE_AREA_BACKING")
            .ok_or("Planning title backing missing")?
            .bounds;
        let textures = TextureSet::parse(payload("gamedata2/GenericTextures640/textures.gtd")?)
            .map_err(|e| e.to_string())?
            .textures
            .iter()
            .map(Surface::from_cached_texture)
            .collect();
        let font = TextureSet::parse(payload("gamedata2/font640/textures.gtd")?)
            .map_err(|e| e.to_string())?;
        // Constructor440b70 selects font1(title), font3(body), and font0
        // for the three Build Quality labels (widget IDs33/35/37).
        // The two action captions use font2 with centered style4.
        let fonts = [
            font.textures[2..4]
                .iter()
                .map(Surface::from_cached_texture)
                .collect(),
            font.textures[6..8]
                .iter()
                .map(Surface::from_cached_texture)
                .collect(),
            font.textures[0..2]
                .iter()
                .map(Surface::from_cached_texture)
                .collect(),
            font.textures[4..6]
                .iter()
                .map(Surface::from_cached_texture)
                .collect(),
        ];
        let tabs = [
            "tahoma12bldnoantip.tab",
            "tahoma10bldnoantip.tab",
            "cust640p.tab",
            "tahoma11noantip.tab",
        ]
        .map(|name| {
            fs::read(installer.content_join("Standard/fonts").content_join(name))
                .map_err(|e| format!("{name}: {e}"))
        });
        let [title, body, quality, buttons] = tabs;
        let styles = openmt2001::session::load_era_styles(&installer.content_join("parameters"))?
            .into_iter()
            .collect();
        let order = image
            .game_data()?
            .get(openmt2001::game_data::presentation::STRATEGIC_SELECTORS)
            .map_err(|e| e.to_string())?
            .business_order;
        let mut block_titles = [None; 52];
        for block in openmt2001::board::Board::from_v14(image)?.blocks {
            *block_titles
                .get_mut(block.id)
                .ok_or("Planning block outside category range")? =
                Some(block_title_id(block.text_id));
        }
        let mut special_residential_groups = [[-1; 4]; 52];
        for (identity, members) in special_residential_groups.iter_mut().enumerate() {
            *members = build_panel::special_residential_group(image, identity as u32)?;
        }
        Ok(Self {
            base,
            textures,
            fonts,
            tabs: [title?, body?, quality?, buttons?],
            strings: strings.iter().map(|s| s.to_vec()).collect(),
            styles,
            order,
            block_titles,
            title_bounds,
            special_residential_groups,
            text_colors: image
                .game_data()?
                .get(openmt2001::game_data::panels::TEXT_PALETTE)
                .map_err(|e| e.to_string())?
                .colors[..17]
                .try_into()
                .map_err(|_| "Panel text color count")?,
            entry_bounds: regions[16],
            input_bounds: openmt2001::ui_mesh::parent_bounds(&mesh, 9)?,
        })
    }
    pub fn entry(&self, renderer: &Renderer, hovered: bool) -> Result<PreparedScene, String> {
        let mut background = self.textures[if hovered { 193 } else { 191 }].clone();
        rect(&mut background, self.entry_bounds, 0xffffffff);
        let mut icon = self.textures[18].clone();
        rect(&mut icon, self.entry_bounds, 0xffffffff);
        renderer.prepare(&[background.draw(), icon.draw()], PROJECTION, None)
    }
    fn label(
        &self,
        pages: &mut [Surface],
        id: u32,
        bounds: [f32; 4],
        color: u32,
    ) -> Result<(), String> {
        ui::text_fit(
            pages,
            &self.tabs[1],
            self.strings
                .get(id as usize)
                .ok_or("Planning language ID")?,
            bounds,
            false,
            color,
        )
    }
    fn heading(&self, pages: &mut [Surface], id: u32, bounds: [f32; 4]) -> Result<(), String> {
        ui::text_widget_style4(
            pages,
            &self.tabs[1],
            self.strings
                .get(id as usize)
                .ok_or("Planning heading language ID")?,
            bounds,
            self.text_colors[planner_text_color_index(id)],
        )
    }
    pub fn open(&self, context: Context) -> Result<State, String> {
        let close = context.entry() == build_panel::Entry::Exit;
        // 424010 uses the retained style lists, not the calendar word. Reload
        // 4806b0/4bc860 leaves the 2000 lists intact when later files are absent.
        let styles = self
            .styles
            .get(openmt2001::building_styles::bank(context.era))
            .ok_or("Planning era outside supplied parameter files")?
            .clone();
        let type_businesses = [
            self.businesses_for(&context, 0)?,
            self.businesses_for(&context, 1)?,
            self.businesses_for(&context, 2)?,
        ];
        let businesses = type_businesses[0].clone();
        let display_rows = display_rows_for(&context, 0, &businesses)?;
        let message = match context.entry() {
            build_panel::Entry::Exit | build_panel::Entry::Open => None,
            build_panel::Entry::Message { text, .. } => Some(text),
        };
        Ok(State {
            input_bounds: self.input_bounds,
            context,
            styles,
            type_businesses,
            businesses,
            display_rows,
            kind: 0,
            tutorial_build_type: -1,
            tutorial_build_use: 999,
            tutorial_activated: None,
            model_variants: 0,
            model_query_key: None,
            step: 0,
            business: None,
            preview_business: None,
            rectangle: None,
            height: 1,
            quality: 0,
            choices: [0; 3],
            scroll: 0,
            pointer: None,
            pressed: None,
            button_down: false,
            list_selected: false,
            scroll_repeat: Default::default(),
            click_latch: None,
            slider_capture: None,
            drag: None,
            plate_cells: PlateCells::default(),
            held_plate: None,
            plate_alpha: 0x80,
            plate_delta: 0x20,
            grid: None,
            activity: Default::default(),
            quote: None,
            preview_cache: None,
            preview_marker_cache: None,
            preview_draws: 0,
            preview_failure: None,
            preview_phase: None,
            release_preview: None,
            pending: None,
            placement_choices_pending: false,
            placement_pending: None,
            quote_request: None,
            needs_quote: false,
            submit: false,
            close,
            restore_property_mode: false,
            message,
            dirty: true,
            prepared: None,
        })
    }
    fn businesses_for(&self, context: &Context, kind: u32) -> Result<Vec<u32>, String> {
        let mut businesses = Vec::new();
        let identity = word(&context.category_record, 0x8c) as usize;
        let members = self
            .special_residential_groups
            .get(identity)
            .ok_or("planning category identity leaves special residential group table")?;
        let special = build_panel::hotel_allowed(
            members,
            context.category_record[5],
            &context.category_owners,
        )?;
        // 4229f0 visits both opening-hour groups only for retail. Row 43
        // enters the residential list through its separate 48a770 gate.
        for hour in [9, 18].into_iter().take(if kind == 0 { 2 } else { 1 }) {
            for &id in &self.order {
                let row = context
                    .catalog
                    .row(id as usize)
                    .ok_or("Planning business index")?;
                if row[0x30] == 0 {
                    continue;
                }
                if id == 43 {
                    if kind == 1 && special {
                        businesses.push(id);
                    }
                    continue;
                }
                if word(row, 0x0c) == kind && (kind != 0 || row[0x5c] == hour) {
                    businesses.push(id);
                }
            }
        }
        Ok(businesses)
    }
    fn paint_title(&self, context: &Context, title: &mut [Surface]) -> Result<Surface, String> {
        // 423409..423459: opaque block colour on the left, one-third alpha
        // on the right, just like the block panel's title backing.
        let color = word(&context.category_record, 0x94);
        let faded = (color & 0x00ff_ffff) | (((color >> 24) / 3) << 24);
        let mut backing = Surface::solid();
        backing.rect(self.title_bounds, [color, color, faded, faded]);
        let block_title = self
            .block_titles
            .get(context.category)
            .copied()
            .flatten()
            .ok_or("Planning block has no original name")?;
        ui::text_widget_style4(
            title,
            &self.tabs[0],
            self.strings
                .get(block_title as usize)
                .ok_or("Planning heading")?,
            [40.403656, 5.6, 175.66975, 28.],
            self.text_colors[0],
        )?;
        Ok(backing)
    }
    fn paint_buttons(
        &self,
        state: &State,
        surfaces: &mut Vec<Surface>,
        captions: &mut [Surface],
    ) -> Result<(), String> {
        // 423914/423bed disable Accept on steps 1-3 and enable it on step 4;
        // here it is also disabled while the form's amount is being fetched.
        // 443090 renders its text before checking the disabled flag, so the
        // caption stays white even while clicks are ignored (424a7f..424a98).
        // 420f20 registers native one-based normal/hover/disabled/pressed
        // handles: Cancel 83/85/144/84, Accept 80/82/144/81.
        for (bounds, label, normal, hover, pressed, disabled) in [
            (CANCEL, 1436, 82, 84, 83, false),
            (
                ACCEPT,
                1511,
                79,
                81,
                80,
                state.step < 3 || state.quote_pending(),
            ),
        ] {
            let over = state.pointer.is_some_and(|point| hit(bounds, point));
            let index = if disabled {
                143
            } else if over && state.pressed.is_some_and(|origin| hit(bounds, origin)) {
                pressed
            } else if over {
                hover
            } else {
                normal
            };
            let mut button = self.textures[index].clone();
            rect(&mut button, bounds, 0xffffffff);
            surfaces.push(button);
            // 420f20 selects font2/style4 over the complete button rectangle.
            ui::text_widget_style4(
                captions,
                &self.tabs[3],
                self.strings
                    .get(label as usize)
                    .ok_or("Planning action language ID")?,
                bounds,
                self.text_colors[0],
            )?;
        }
        Ok(())
    }
    pub fn prepare(&self, renderer: &Renderer, state: &mut State) -> Result<(), String> {
        if !state.dirty {
            return Ok(());
        }
        let mut surfaces = self.base.clone();
        let mut title = self.fonts[0].clone();
        surfaces.push(self.paint_title(&state.context, &mut title)?);
        // Shared MPP mode3 takes the default title icon path in 41edb0.
        let mut title_icon = self.textures[20].clone();
        let title_icon_bounds = [
            35.,
            5.,
            35. + title_icon.width as f32,
            5. + title_icon.height as f32,
        ];
        rect(&mut title_icon, title_icon_bounds, 0xffffffff);
        surfaces.push(title_icon);
        let mut body = self.fonts[1].clone();
        let mut quality_font = if state.step == 3 && state.kind != 2 {
            self.fonts[2].clone()
        } else {
            Vec::new()
        };
        let mut panel = Surface::solid();
        let mut controls = Vec::new();
        let step_titles = [1512, 1522, 1514, 1515];
        // Supplied native captures show only completed/current stage circles:
        // two in Screenshots/4.jpg, all four in Screenshots/3.jpg.
        for (i, bounds) in STEPS.into_iter().enumerate().take(state.step + 1) {
            let mut background = self.textures[if i == state.step { 15 } else { 14 }].clone();
            rect(&mut background, bounds, 0xffffffff);
            surfaces.push(background);
            // Native probe records texture handles(index+1), not indices.
            let mut icon = self.textures[176 + i].clone();
            rect(
                &mut icon,
                bounds,
                if i <= state.step {
                    0xffffffff
                } else {
                    0xff777777
                },
            );
            surfaces.push(icon);
        }
        if let Some(id) = state.message {
            // 404eb0 gates planner entry on the Build page. Its 1406
            // message uses the font3/style0 title built at 405fe2..406008,
            // with 148.4 units of wrap width, also in this fallback view.
            crate::locator::report_text::paint_title(
                &mut body,
                &self.tabs[1],
                crate::locator::report_text::rights_message_bounds([30.4, 29.6, 188.8, 320.]),
                self.strings
                    .get(id as usize)
                    .ok_or("Planning language ID")?,
                crate::locator::report_text::Align::Left,
                self.text_colors[0],
            )?;
        } else {
            // 422d30/422fd0 enable the text-widget background on every
            // visible stage heading. 4419f0 draws these quads before glyphs.
            for bounds in STEP_TITLES.into_iter().take(state.step + 1) {
                panel.rect(bounds, [0xff01762f; 4]);
            }
            // The completed-stage choice widgets carry their own navy fill.
            for bounds in STEP_CHOICES.into_iter().take(state.step) {
                panel.rect(bounds, [0xff000a48; 4]);
            }
            match state.step {
                0 => {
                    self.heading(&mut body, 1512, STEP_TITLES[0])?;
                    // Profile-list draw 42e4ac/42e4b5 selects font3/cyan9.
                    for (row, kind) in visible_types(&state.context).enumerate() {
                        ui::text(
                            &mut body,
                            &self.tabs[1],
                            self.strings
                                .get(type_text(kind as u32) as usize)
                                .ok_or("Planning type label")?,
                            type_text_bounds(row),
                            false,
                            self.text_colors[9],
                        )?;
                    }
                }
                1 => {
                    self.heading(&mut body, 1512, STEP_TITLES[0])?;
                    self.label(
                        &mut body,
                        type_text(state.kind),
                        STEP_CHOICES[0],
                        self.text_colors[0],
                    )?;
                    self.heading(&mut body, 1522, STEP_TITLES[1])?;
                    for (n, &row) in state
                        .display_rows
                        .iter()
                        .skip(state.scroll)
                        .take(BUSINESS_ROWS)
                        .enumerate()
                    {
                        let top = BUSINESS_ROW_TOP + n as f32 * BUSINESS_ROW_HEIGHT;
                        let bounds = [32., top, BUSINESS_LIST[2], BUSINESS_LIST[3]];
                        if let Some((bounds, color)) = business_heading_band(row, n) {
                            panel.rect(bounds, [color; 4]);
                        }
                        let label = match row {
                            BusinessRow::Heading(label) => label,
                            BusinessRow::Separator => continue,
                            BusinessRow::Business(id) => {
                                if state.preview_business == Some(id) {
                                    let (bounds, color) = business_selection(n);
                                    panel.rect(bounds, [color; 4]);
                                }
                                word(state.context.catalog.row(id as usize).unwrap(), 4)
                            }
                        };
                        ui::text(
                            &mut body,
                            &self.tabs[1],
                            self.strings
                                .get(label as usize)
                                .ok_or("Planning business label")?,
                            bounds,
                            false,
                            self.text_colors[row.text_color_index()],
                        )?;
                    }
                    ui::Slider {
                        bounds: BUSINESS_SCROLL,
                        vertical: true,
                        value: state.scroll as f32,
                        range: [0., state.business_scroll_maximum() as f32],
                        pointer: state.pointer,
                        pressed: state.pressed,
                    }
                    .paint(&mut panel, &mut controls, &self.textures);
                    panel.rect([30.4, 163.6, 188.8, 177.6], [0xff01762f; 4]);
                    self.heading(&mut body, 1513, [30.4, 163.6, 188.8, 177.6])?;
                    if let Some(business) = state.preview_business {
                        for (i, text_id) in state
                            .context
                            .provides_text_ids(business)?
                            .into_iter()
                            .enumerate()
                        {
                            ui::text(
                                &mut body,
                                &self.tabs[1],
                                self.strings
                                    .get(text_id as usize)
                                    .ok_or("Planning Provides language ID")?,
                                provides_row_bounds(i),
                                false,
                                self.text_colors[PROVIDES_TEXT_COLOR_INDEX],
                            )?;
                        }
                    }
                }
                2 => {
                    // The original planner retains completed stage captions
                    // and choices while the player drags the base plate.
                    for (i, id) in step_titles.into_iter().enumerate().take(3) {
                        self.heading(&mut body, id, STEP_TITLES[i])?;
                    }
                    self.label(
                        &mut body,
                        type_text(state.kind),
                        STEP_CHOICES[0],
                        self.text_colors[0],
                    )?;
                    let row = state
                        .context
                        .catalog
                        .row(state.business.ok_or("No planning business")? as usize)
                        .ok_or("Planning catalog")?;
                    self.label(
                        &mut body,
                        word(row, 4),
                        STEP_CHOICES[1],
                        self.text_colors[0],
                    )?;
                    ascii(
                        &mut body,
                        &self.tabs[1],
                        &state.plate_cells.label(),
                        STEP_CHOICES[2],
                    )?;
                }
                _ => {
                    let row = state
                        .context
                        .catalog
                        .row(state.business.ok_or("No planning business")? as usize)
                        .ok_or("Planning catalog")?;
                    // Supplied v1.4 screenshot 3.jpg keeps all four stage captions
                    // visible above the adjustment controls. Their sublines show
                    // the choices already made in the first three stages.
                    for (i, id) in step_titles.into_iter().enumerate() {
                        self.heading(&mut body, id, STEP_TITLES[i])?;
                    }
                    self.label(
                        &mut body,
                        type_text(state.kind),
                        STEP_CHOICES[0],
                        self.text_colors[0],
                    )?;
                    self.label(
                        &mut body,
                        word(row, 4),
                        STEP_CHOICES[1],
                        self.text_colors[0],
                    )?;
                    if let Some([x0, y0, x1, y1]) = state.rectangle {
                        ascii(
                            &mut body,
                            &self.tabs[1],
                            &plate_size_label([x0, y0, x1, y1]),
                            STEP_CHOICES[2],
                        )?;
                    }
                    if state.kind != 2 {
                        ui::text_widget_style0(
                            &mut body,
                            &self.tabs[1],
                            self.strings.get(1516).ok_or("Planning Floors caption")?,
                            [30.4, 127.6, 188.8038, 141.6],
                            self.text_colors[planner_text_color_index(1516)],
                        )?;
                        let floors = formatted_pair(
                            self.strings.get(1519).ok_or("Planning step count text")?,
                            state.height,
                            word(row, 0x44) as i32,
                        )?;
                        ui::text_widget_style5(
                            &mut body,
                            &self.tabs[1],
                            &floors,
                            [30.4, 127.6, 188.8, 141.6],
                            self.text_colors[0],
                        )?;
                        ui::Slider {
                            bounds: FLOOR_SLIDER,
                            vertical: false,
                            value: state.height as f32,
                            range: [word(row, 0x48) as f32, word(row, 0x44) as f32],
                            pointer: state.pointer,
                            pressed: state.pressed,
                        }
                        .paint(&mut panel, &mut controls, &self.textures);
                        ui::text_widget_style0(
                            &mut body,
                            &self.tabs[1],
                            self.strings
                                .get(1520)
                                .ok_or("Planning Build Quality caption")?,
                            [30.4, 157.6, 188.8038, 171.6],
                            self.text_colors[planner_text_color_index(1520)],
                        )?;
                        // Native child31 is a filled navy text widget behind
                        // the quality choices, even though its text is empty.
                        panel.rect([30.4, 171.6, 188.8038, 185.6], [0xff000a48; 4]);
                        for (i, id) in [1656, 1655, 1657].into_iter().enumerate() {
                            let bounds = QUALITY[i];
                            // Native 43ed20 receives texture handles 175/176 here.
                            // Handles are one-based in the original registry.
                            let mut radio =
                                self.textures[if state.quality == i { 174 } else { 175 }].clone();
                            rect(&mut radio, bounds, 0xffffffff);
                            controls.push(radio);
                            ui::text_widget_style3(
                                &mut quality_font,
                                &self.tabs[2],
                                self.strings.get(id).ok_or("Planning quality label")?,
                                [bounds[2], bounds[1], bounds[2] + 100., bounds[3]],
                                self.text_colors[0],
                            )?;
                        }
                        ui::text_widget_style0(
                            &mut body,
                            &self.tabs[1],
                            self.strings
                                .get(1518)
                                .ok_or("Planning Build Style caption")?,
                            [30.4, 186.6, 188.8038, 200.6],
                            self.text_colors[planner_text_color_index(1518)],
                        )?;
                        let count = state.design_count();
                        let style = formatted_pair(
                            self.strings.get(1519).ok_or("Planning step count text")?,
                            state.choices[state.quality] + 1,
                            count as i32,
                        )?;
                        ui::text_widget_style5(
                            &mut body,
                            &self.tabs[1],
                            &style,
                            [30.4, 186.6, 188.8, 200.6],
                            self.text_colors[0],
                        )?;
                        ui::Slider {
                            bounds: STYLE_SLIDER,
                            vertical: false,
                            value: state.choices[state.quality] as f32,
                            range: [0., count.saturating_sub(1) as f32],
                            pointer: state.pointer,
                            pressed: state.pressed,
                        }
                        .paint(&mut panel, &mut controls, &self.textures);
                    }
                    self.heading(
                        &mut body,
                        if state.kind == 2 { 1523 } else { 1521 },
                        [30.4, 213.6, 188.8, 227.6],
                    )?;
                    if let Some(quote) = &state.quote {
                        // Child39 carries the quoted amount on its own navy
                        // text-widget background in the original constructor.
                        panel.rect([30.4, 229.6, 188.8038, 243.6], [0xff000a48; 4]);
                        let amount = ui::formatted_float_money(
                            quote.total,
                            self.strings.get(2243).ok_or("Planning board currency")?,
                            self.strings.get(2244).and_then(|value| value.first()) != Some(&0x4c),
                        )?;
                        ui::text(
                            &mut body,
                            &self.tabs[1],
                            &amount,
                            [30.4, 229.6, 188.8, 243.6],
                            true,
                            self.text_colors[0],
                        )?;
                    }
                    if state.kind != 2
                        && let Some([x0, y0, x1, y1]) = state.rectangle
                    {
                        // Child25 is the filled capacity field.
                        panel.rect([30.4, 243.6, 188.8038, 257.6], [0xff000a48; 4]);
                        let area = (x1 - x0 + 1) * (y1 - y0 + 1);
                        let height = u8::try_from(state.height)
                            .map_err(|_| "Planning floor count outside byte")?;
                        let (caption, capacity) = if state.kind == 1 {
                            // 42453f..424585 uses BuildingInfo+34 and the
                            // residential building-capacity rounding path.
                            let mut record = [0u8; openmt2001::building_pool::RECORD_SIZE];
                            record[4..8].copy_from_slice(&[x0 as u8, y0 as u8, x1 as u8, y1 as u8]);
                            record[8] = height;
                            (
                                1525,
                                openmt2001::building_pool::capacity(
                                    &record,
                                    f32::from_bits(word(row, 0x34)),
                                ),
                            )
                        } else {
                            (
                                1524,
                                openmt2001::economy::stock_capacity(
                                    area,
                                    height,
                                    f32::from_bits(word(row, 0x58)),
                                ),
                            )
                        };
                        let label = formatted_integer(
                            self.strings.get(caption).ok_or("Planning capacity text")?,
                            capacity,
                        )?;
                        ui::text(
                            &mut body,
                            &self.tabs[1],
                            &label,
                            [30.4, 243.6, 188.8, 257.6],
                            true,
                            self.text_colors[0],
                        )?;
                    }
                }
            }
            // 420f20 allocates one back arrow beside each completed stage
            // choice. Native handles 98/100/99 are normal/hover/pressed.
            for bounds in STEP_BACK.into_iter().take(state.step) {
                let over = state.pointer.is_some_and(|point| hit(bounds, point));
                let index = if over && state.pressed.is_some_and(|origin| hit(bounds, origin)) {
                    98
                } else if over {
                    99
                } else {
                    97
                };
                let mut arrow = self.textures[index].clone();
                rect(&mut arrow, bounds, 0xffffffff);
                controls.push(arrow);
            }
        }
        let mut button_captions = self.fonts[3].clone();
        self.paint_buttons(state, &mut surfaces, &mut button_captions)?;
        surfaces.push(panel);
        surfaces.extend(controls);
        surfaces.extend(title);
        surfaces.extend(body);
        surfaces.extend(quality_font);
        surfaces.extend(button_captions);
        state.prepared = Some(renderer.prepare(
            &surfaces.iter().map(Surface::draw).collect::<Vec<_>>(),
            PROJECTION,
            None,
        )?);
        state.dirty = false;
        Ok(())
    }
}
fn ascii(pages: &mut [Surface], tab: &[u8], s: &str, bounds: [f32; 4]) -> Result<(), String> {
    let encoded = s
        .bytes()
        .map(|b| {
            if (32..=126).contains(&b) {
                b - 32
            } else {
                b'?' - 32
            }
        })
        .collect::<Vec<_>>();
    ui::text_fit(pages, tab, &encoded, bounds, false, 0xffffffff)
}
fn formatted_integer(template: &[u8], value: i32) -> Result<Vec<u8>, String> {
    // The v1.4 language row uses encoded "%d" (0x05, 'D'). Preserve its
    // localized prefix and suffix while replacing that single conversion.
    let marker = template
        .windows(2)
        .position(|pair| pair == [5, b'D'])
        .ok_or("Planning integer label lacks native placeholder")?;
    let mut text = template[..marker].to_vec();
    text.extend(value.to_string().bytes().map(|b| b - 32));
    text.extend_from_slice(&template[marker + 2..]);
    Ok(text)
}
fn formatted_pair(template: &[u8], first: i32, second: i32) -> Result<Vec<u8>, String> {
    formatted_integer(&formatted_integer(template, first)?, second)
}
fn slider_arrows(bounds: [f32; 4]) -> [[f32; 4]; 2] {
    ui::slider_arrows(bounds, false)
}
fn slider_track(bounds: [f32; 4]) -> [f32; 4] {
    ui::slider_track(bounds, false)
}
fn slider_selection(track: [f32; 4], point: f32, maximum: i32) -> i32 {
    ui::slider_selection(track, point, maximum, false)
}
fn slider_arrow_step(bounds: [f32; 4], point: [f32; 2], press: [f32; 2]) -> Option<i32> {
    slider_arrows(bounds)
        .into_iter()
        .position(|arrow| hit(arrow, point) && hit(arrow, press))
        .map(|index| if index == 0 { -1 } else { 1 })
}
#[cfg(test)]
fn slider_handle(track: [f32; 4], selection: i32, maximum: i32) -> [f32; 4] {
    ui::slider_handle(track, selection, maximum, false)
}
#[cfg(test)]
fn slider_edges(bounds: [f32; 4]) -> [[[f32; 2]; 4]; 2] {
    ui::slider_edges(bounds)
}
#[cfg(test)]
fn slider_arrow_texture(side: usize, pressed: bool, hovered: bool, enabled: bool) -> usize {
    ui::slider_arrow_texture(side, pressed, hovered, enabled, false)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BusinessRow {
    Heading(u32),
    Separator,
    Business(u32),
}

impl BusinessRow {
    fn text_color_index(self) -> usize {
        // 4317f0 -> 431ba0 assigns heading style16. Business rows receive
        // cyan style9 from 4229f0 -> 431b70 after their append.
        match self {
            Self::Heading(_) => 16,
            Self::Business(_) | Self::Separator => 9,
        }
    }

    fn business(self) -> Option<u32> {
        match self {
            Self::Business(id) => Some(id),
            Self::Heading(_) | Self::Separator => None,
        }
    }
}

fn display_rows_for(
    context: &Context,
    kind: u32,
    businesses: &[u32],
) -> Result<Vec<BusinessRow>, String> {
    if kind != 0 {
        return Ok(businesses
            .iter()
            .copied()
            .map(BusinessRow::Business)
            .collect());
    }
    // 4229f0 appends both retail hour groups through 4317f0, with a blank
    // 431860 row between them. All three rows occupy list/scroll slots.
    let mut rows = vec![BusinessRow::Heading(1526)];
    for hour in [9, 18] {
        if hour == 18 {
            rows.push(BusinessRow::Separator);
            rows.push(BusinessRow::Heading(1527));
        }
        for &id in businesses {
            let row = context
                .catalog
                .row(id as usize)
                .ok_or("Planning business index")?;
            if row[0x5c] == hour {
                rows.push(BusinessRow::Business(id));
            }
        }
    }
    Ok(rows)
}

pub struct State {
    input_bounds: [f32; 4],
    pub context: Context,
    styles: Styles,
    businesses: Vec<u32>,
    display_rows: Vec<BusinessRow>,
    type_businesses: [Vec<u32>; 3],
    kind: u32,
    tutorial_build_type: i32,
    tutorial_build_use: i32,
    tutorial_activated: Option<u32>,
    model_variants: usize,
    // The original 423c20 total is the current 868190 template-match count
    // times the selected quality bank length. Keep its query independent of
    // the slower worker quote so the caption never displays an invented zero.
    model_query_key: Option<([i32; 4], i32, u32, usize)>,
    pub step: usize,
    business: Option<u32>,
    preview_business: Option<u32>,
    rectangle: Option<[i32; 4]>,
    height: i32,
    quality: usize,
    choices: [i32; 3],
    scroll: usize,
    pointer: Option<[f32; 2]>,
    pressed: Option<[f32; 2]>,
    button_down: bool,
    list_selected: bool,
    /// Press no frame has serviced yet; still held here after a quick release.
    scroll_repeat: ui::ButtonRepeat,
    click_latch: Option<u8>,
    // Original432360 event5 retains the slider until event6, including
    // samples outside its track. A release does not sample a new value.
    slider_capture: Option<usize>,
    drag: Option<u8>,
    plate_cells: PlateCells,
    held_plate: Option<([i32; 4], u32)>,
    plate_alpha: i32,
    plate_delta: i32,
    pub grid: Option<[[f32; 2]; 64]>,
    pub activity: std::sync::Arc<std::sync::Mutex<build_panel::Activity>>,
    pub quote: Option<BuildInspection>,
    preview_cache: Option<PreparedScene>,
    preview_marker_cache: Option<PreparedScene>,
    preview_draws: usize,
    preview_failure: Option<String>,
    preview_phase: Option<u32>,
    pub(super) release_preview: Option<Box<dyn Fn()>>,
    pub pending: Option<mpsc::Receiver<openmt2001::session::BuildReply>>,
    placement_choices_pending: bool,
    pub placement_pending: Option<mpsc::Receiver<crate::build_panel::PlacementReply>>,
    pub quote_request: Option<Request>,
    pub needs_quote: bool,
    pub submit: bool,
    pub close: bool,
    /// Matched 0x424600 explicit Confirm/Cancel exit, not activity invalidation.
    pub restore_property_mode: bool,
    message: Option<u32>,
    pub dirty: bool,
    pub prepared: Option<PreparedScene>,
}
impl Drop for State {
    fn drop(&mut self) {
        self.release_reservation();
    }
}

impl State {
    /// Publish the form, then consume only the worker's activity-tick sample.
    /// Selection/slider input still has its own immediate quote route.
    pub fn activity(&mut self, admitted: bool) -> Result<(), String> {
        let mut request = self.request().ok();
        if let Some(request) = &mut request {
            request.displayed_quote = 0.;
        }
        let refresh = {
            let mut activity = self
                .activity
                .lock()
                .map_err(|_| "Planner activity poisoned")?;
            activity.category = self.context.category;
            activity.admitted = admitted && !self.close;
            if activity.request != request {
                activity.request = request.clone();
                // A previous form's price is filtered below. Still consume
                // its validity result: a concurrent edit must not lose a close.
            }
            if activity.admitted {
                activity.refresh.take()
            } else {
                None
            }
        };
        if let Some(refresh) = refresh {
            let refresh = refresh?;
            // 0x424600 tests category+6c == 1 and player+10 == 0 before
            // styles, dimensions or price. Ownership/occupancy are not exits.
            if build_panel::controller_exits(
                refresh.context.category_record[0x6c],
                refresh.context.player_active,
            ) {
                // 0x4250c8 disables G, selects main mode 1 and presents A.
                // The existing close/drop route restores the property panel
                // and releases the preview, without a click sound.
                self.close = true;
                return Ok(());
            }
            self.context = refresh.context;
            if refresh.request == request
                && self.pending.is_none()
                && !self.needs_quote
                && let (Some(quote), Some(sample)) = (&mut self.quote, refresh.quote)
            {
                quote.total = sample.total;
                quote.affordable = sample.affordable;
                quote.command.components = sample.components;
            }
            self.dirty = true;
        }
        Ok(())
    }

    fn type_at(&self, point: [f32; 2]) -> Option<usize> {
        visible_types(&self.context)
            .enumerate()
            .find(|(row, _)| {
                let bounds = type_row_bounds(*row);
                hit(bounds, point) && point[1] < bounds[3]
            })
            .map(|(_, kind)| kind)
    }
    /// Record a planner failure. The original planner has no caption for
    /// these, so it is logged rather than drawn.
    pub fn fail(&mut self, error: String) {
        eprintln!("Build planner: {error}");
    }
    fn parent_hit(&self, pointer: [f32; 2]) -> bool {
        openmt2001::ui_mesh::parent_hit(self.input_bounds, pointer, [0., 0.])
    }
    pub fn take_placement_request(&mut self) -> bool {
        std::mem::take(&mut self.placement_choices_pending)
    }
    pub fn apply_placement_choices(&mut self, choices: [i32; 3]) {
        self.placement_choices_pending = false;
        self.placement_pending = None;
        self.choices = choices;
        self.model_query_key = None;
        self.step = 3;
        self.changed();
    }
    fn design_count(&self) -> usize {
        let columns = self
            .quote
            .as_ref()
            .and_then(|quote| quote.preview.as_ref())
            .map_or(self.model_variants, |preview| preview.model_variants);
        // Original423c20: styles per quality * selected template columns.
        self.styles.qualities[self.quality].len() * columns
    }
    pub fn sync_model_variants(&mut self, build_bytes: &[u8]) -> Result<(), String> {
        if self.step != 3 || self.kind == 2 {
            return Ok(());
        }
        let rectangle = self.rectangle.ok_or("Planning footprint unselected")?;
        let key = (rectangle, self.height, self.kind, self.quality);
        if self.model_query_key == Some(key) {
            return Ok(());
        }
        let request = self.request()?;
        let spec = openmt2001::scene::BuildingSpec {
            block: String::new(), // Template search depends on lot/type, not block name.
            lot: [
                u8::try_from(request.origin[0]).map_err(|_| "Planning lot X")?,
                u8::try_from(request.origin[1]).map_err(|_| "Planning lot Y")?,
                u8::try_from(request.size[0]).map_err(|_| "Planning lot width")?,
                u8::try_from(request.size[1]).map_err(|_| "Planning lot depth")?,
            ],
            height: u8::try_from(request.height).map_err(|_| "Planning height")?,
            kind: u8::try_from(request.kind).map_err(|_| "Planning kind")?,
            variation: request.packed_model,
            quality: request.quality,
            businesses: Vec::new(),
        };
        let file = openmt2001::build_file::BuildFile::parse(build_bytes)?;
        self.model_variants = openmt2001::scene::SceneBuilding::model_variant_count(&spec, &file)?;
        self.model_query_key = Some(key);
        // Original423c20 updates the slider range;432600 clamps its retained
        // index and sends event25 to424600, which stores the selected quality's
        // choice and rebuilds the preview. Keep requests and the caption on
        // that same choice, without rerolling the other quality banks.
        let count = self.styles.qualities[self.quality].len() * self.model_variants;
        if count > 0 {
            let choice = self.choices[self.quality].clamp(0, count as i32 - 1);
            if choice != self.choices[self.quality] {
                self.choices[self.quality] = choice;
                self.changed();
            }
        }
        self.dirty = true;
        Ok(())
    }
    /// Original controller+788 is consulted only by the type-click producer
    /// (424f96). Changing this restriction does not rewrite a selected form.
    pub fn set_tutorial_build_type(&mut self, kind: i32) {
        self.tutorial_build_type = kind;
    }
    /// Native planner+78c admits a use-list index when it matches, or when
    /// the retained gate is -1/999. 425034 publishes tutorial87 before this
    /// selection check, so a rejected row still has its native callback.
    pub fn set_tutorial_build_use(&mut self, use_index: i32) {
        self.tutorial_build_use = use_index;
    }
    pub fn take_tutorial_control(&mut self) -> Option<u32> {
        self.tutorial_activated.take()
    }
    pub fn tutorial_control_pressed(&self) -> bool {
        self.pressed.is_some() || self.drag.is_some()
    }
    /// Footprint input is a controller producer, not registered widget88;
    /// native88 is emitted only after a successful footprint commit.
    pub fn tutorial_drag_at(&self) -> bool {
        self.step == 2
            && self.pointer.is_some_and(|p| {
                !self.parent_hit(p)
                    && self.grid.as_ref().is_some_and(|grid| {
                        build_panel::nearest_cell(
                            &build_panel::cell_centers(grid),
                            p.map(|v| (v * 2.) as i32),
                        )
                        .ok()
                        .flatten()
                        .is_some()
                    })
            })
    }
    pub fn tutorial_control_at(&self) -> Option<u32> {
        let p = self.pointer?;
        if hit(CANCEL, p) {
            return Some(98);
        }
        if self.message.is_some() {
            return None;
        }
        if hit(ACCEPT, p) && self.can_confirm() {
            return Some(97);
        }
        if self.step > 2 && hit(STEP_BACK[2], p) {
            return Some(89);
        }
        if let Some(step) = self.completed_choice_at(p) {
            return Some(100 + step as u32);
        }
        if self.step > 2 && hit(STEP_CHOICES[2], p) {
            return Some(90);
        }
        match self.step {
            0 => self
                .type_at(p)
                .filter(|&kind| {
                    !self.type_businesses[kind].is_empty()
                        && (self.tutorial_build_type == -1
                            || self.tutorial_build_type == kind as i32)
                })
                .map(|_| 86),
            1 => self.hovered_business().map(|_| 87),
            2 => None,
            3 if self.kind != 2 => {
                if let Some(q) = QUALITY.iter().position(|r| hit(*r, p)) {
                    return Some(94 + q as u32);
                }
                if hit(FLOOR_SLIDER, p) {
                    return Some(93);
                }
                if hit(STYLE_SLIDER, p) {
                    return Some(92);
                }
                None
            }
            _ => None,
        }
    }
    /// Input permission includes the attached scrollbar, which emits no
    /// business-selection callback. Keep callback lookup on the actual rows.
    pub fn tutorial_input_control_at(&self) -> Option<u32> {
        self.tutorial_control_at().or_else(|| {
            (self.step == 1
                && self.message.is_none()
                && self.pointer.is_some_and(|p| hit(BUSINESS_SCROLL, p)))
            .then_some(87)
        })
    }
    fn completed_choice_at(&self, p: [f32; 2]) -> Option<usize> {
        // 0x420f20 overlays the captions with transparent mode-3 children,
        // ending 22 units short of the text's right edge (before the arrows).
        // 0x423900 exposes the footprint child (tutorial102) only at stage3.
        STEP_CHOICES
            .iter()
            .take(self.step)
            .position(|&[l, t, r, b]| hit([l, t, r - 22., b], p))
    }
    fn release_reservation(&self) {
        if let Some(release) = &self.release_preview {
            release();
        }
    }

    pub fn reset_preview(&mut self) {
        self.preview_cache = None;
        self.preview_marker_cache = None;
        self.preview_draws = 0;
        self.preview_failure = None;
        self.preview_phase = None;
    }
    /// Quote-specific original model materials upload once; camera changes only
    /// rewrite the retained uniform buffers. A diagnostic shell is used only if
    /// the supplied original facade/roof materials cannot be resolved.
    pub fn preview(
        &mut self,
        renderer: &Renderer,
        camera: [f32; 16],
        fog: Option<openmt2001::render::EyeFog>,
        selection: &crate::selection::Assets,
        files: PreviewFiles<'_>,
    ) -> Result<Option<&PreparedScene>, String> {
        if self
            .quote
            .as_ref()
            .and_then(|q| q.preview.as_ref())
            .is_none()
        {
            return Ok(None);
        }
        if self.preview_phase != Some(files.phase) {
            self.reset_preview();
        }
        if self.preview_cache.is_none() {
            let building = self
                .quote
                .as_ref()
                .unwrap()
                .preview
                .as_ref()
                .unwrap()
                .clone();
            let original = render_scene::assemble(render_scene::Request {
                build_file: files.build_file,
                source: render_scene::Source::Preview(building.clone()),
                original: Some(OriginalAssets {
                    executable: files.executable,
                    directory: files.directory,
                    archive: files.archive,
                }),
                suncols: Some(files.suncols),
                phase: Some(files.phase),
                camera: None,
                width: crate::frame_target::LOGICAL_SIZE[0],
                height: crate::frame_target::LOGICAL_SIZE[1],
                animated: false,
            })
            .and_then(|scene| {
                if scene.draws.is_empty() {
                    return Err("original preview has no material surfaces".into());
                }
                let draws = scene
                    .draws
                    .iter()
                    .map(|draw| draw.borrowed())
                    .collect::<Vec<_>>();
                let prepared = renderer.prepare(&draws, camera, fog)?;
                let marker = selection
                    .preview_marker_surface(&scene)
                    .and_then(|surface| {
                        let mut draw = surface.draw();
                        draw.mode = openmt2001::render::SurfaceMode::StaticLit;
                        renderer.prepare(&[draw], camera, fog)
                    });
                Ok((prepared, draws.len(), marker))
            });
            match original {
                Ok((prepared, count, marker)) => {
                    self.preview_cache = Some(prepared);
                    match marker {
                        Ok(marker) => self.preview_marker_cache = Some(marker),
                        Err(error) => eprintln!("Original planning marker unavailable: {error}"),
                    }
                    self.preview_draws = count;
                }
                Err(error) => {
                    eprintln!("Original planning model unavailable: {error}");
                    self.preview_failure = Some(error.clone());
                    self.dirty = true;
                    self.preview_cache =
                        Some(diagnostic_preview(renderer, camera, fog, &building)?);
                    self.preview_draws = 1;
                }
            }
            self.preview_phase = Some(files.phase);
        }
        let prepared = self.preview_cache.as_ref().unwrap();
        for index in 0..self.preview_draws {
            renderer.update_camera(prepared, index, camera, fog)?;
        }
        if let Some(marker) = &self.preview_marker_cache {
            renderer.update_camera(marker, 0, camera, fog)?;
        }
        Ok(Some(prepared))
    }
    pub fn preview_marker(&self) -> Option<&PreparedScene> {
        self.preview_marker_cache.as_ref()
    }
    #[cfg(all(test, feature = "capture"))]
    pub fn preview_failure(&self) -> Option<&str> {
        self.preview_failure.as_deref()
    }
    pub fn project_grid(
        &mut self,
        camera: openmt2001::flyby::CameraSample,
        center: [f32; 2],
        world_size: [f32; 2],
        layout: crate::render_settings::FrameLayout,
        target: [u32; 2],
    ) -> Result<(), String> {
        use openmt2001::{camera as cpu, picking};
        let view = cpu::translated_scene_view(
            cpu::scene_view_with_up(camera.eye, camera.target, camera.up),
            [center[0], 0., center[1]],
        );
        let bounds = picking::category_bounds([])?.map(|p| cpu::transform_scene_point(view, p));
        let [near, far] = cpu::city_clip(camera.eye[1])?;
        let projection = picking::QueryProjection::new(
            world_size[0],
            world_size[1],
            camera.vertical_fov,
            near,
            far,
        )?;
        let viewport = layout
            .preserves_ui_aspect_over_world()
            .then(|| openmt2001::render::aspect_ui_viewport(target[0], target[1]));
        self.grid = Some(build_panel::grid_points(&bounds)?.map(|p| {
            let point = projection.project_coordinates(p);
            if let Some([x, y, width, height]) = viewport {
                // The world fills the target; the plate and its pointer share
                // the centred UI canvas. Invert its viewport for each anchor.
                return [
                    (point[0] * target[0] as f32 / world_size[0] - x as f32) * 1280. / width as f32,
                    (point[1] * target[1] as f32 / world_size[1] - y as f32) * 960. / height as f32,
                ];
            }
            // Preserve the original stretch/pillarbox arithmetic.
            [
                point[0] / (world_size[0] / 1280.),
                point[1] / (world_size[1] / 960.),
            ]
        }));
        Ok(())
    }
    fn footprint_allowed(&self, [x0, y0, x1, y1]: [i32; 4]) -> bool {
        let Some(row) = self
            .business
            .and_then(|business| self.context.catalog.row(business as usize))
        else {
            return false;
        };
        let w = x1 - x0 + 1;
        let h = y1 - y0 + 1;
        let occupancy: &[u8; 49] = self.context.category_record[0x9c..0xcd].try_into().unwrap();
        w < 7
            && h < 7
            && w * h >= word(row, 0x38) as i32
            && w * h <= word(row, 0x3c) as i32
            && w.max(h) <= word(row, 0x40) as i32
            && openmt2001::building_pool::can_place(occupancy, [x0, y0, x1, y1])
    }
    /// UI occupancy skips the update at 0x4c2bed, but 0x4b48ee still draws
    /// the last active rectangle and colour. Keep draw state separate from input.
    fn plate_rectangle_color(&mut self) -> Result<Option<([i32; 4], u32)>, String> {
        if self.step != 2 || self.drag.is_none() || !self.button_down {
            self.held_plate = None;
            return Ok(None);
        }
        let Some(pointer) = self.pointer else {
            return Ok(self.held_plate);
        };
        if self.parent_hit(pointer) {
            return Ok(self.held_plate);
        }
        let Some(grid) = &self.grid else {
            return Ok(None);
        };
        let Some(last) = build_panel::nearest_cell(
            &build_panel::cell_centers(grid),
            pointer.map(|v| (v * 2.) as i32),
        )?
        else {
            return Ok(None);
        };
        let Some(first) = self.drag else {
            return Ok(None);
        };
        let rectangle = build_panel::rectangle_from_cells(first, last)?;
        // 0x4c369a resets alpha on each held update, before white/red selection.
        self.plate_alpha = 0x80;
        let rgb = if self.footprint_allowed(rectangle) {
            0x00ff_ffff
        } else {
            0x00ff_0000
        };
        let color = ((self.plate_alpha as u32) << 24) | rgb;
        self.held_plate = Some((rectangle, color));
        let next = self.plate_alpha + self.plate_delta;
        if !(0..=255).contains(&next) {
            self.plate_alpha = next.clamp(0, 255);
            self.plate_delta = -self.plate_delta;
        } else {
            self.plate_alpha = next;
        }
        Ok(self.held_plate)
    }

    pub fn grid_overlay(&mut self, renderer: &Renderer) -> Result<Option<PreparedScene>, String> {
        let Some(([x0, y0, x1, y1], color)) = self.plate_rectangle_color()? else {
            return Ok(None);
        };
        let Some(grid) = &self.grid else {
            return Ok(None);
        };
        let ids = [
            x0 * 8 + y0,
            (x1 + 1) * 8 + y0,
            (x1 + 1) * 8 + y1 + 1,
            x0 * 8 + y1 + 1,
        ];
        let mut surface = Surface::solid();
        surface.quad(
            ids.map(|i| grid[i as usize].map(|v| v * 0.5)),
            [[0.; 2]; 4],
            [color; 4],
        );
        Ok(Some(renderer.prepare(
            &[surface.draw()],
            PROJECTION,
            None,
        )?))
    }
    /// Original 0x4c3730 moves the current drag cell to the lot cell nearest
    /// the pointer while the button is held, so the step-3 row follows the
    /// plate. Like the plate, it holds still while the pointer is on the panel.
    fn track_plate(&mut self) {
        if self.step != 2 || self.drag.is_none() {
            return;
        }
        let (Some(grid), Some(p)) = (&self.grid, self.pointer) else {
            return;
        };
        if self.parent_hit(p) {
            return;
        }
        if let Ok(Some(cell)) =
            build_panel::nearest_cell(&build_panel::cell_centers(grid), p.map(|v| (v * 2.) as i32))
        {
            self.plate_cells.track(cell);
        }
    }
    pub fn pointer(&mut self, point: Option<[i32; 2]>) {
        let p = point.map(|p| p.map(|v| v as f32 * 0.5));
        if p != self.pointer {
            self.pointer = p;
            self.track_plate();
            self.dirty = true;
        }
        self.sample_captured_slider();
        self.refresh_business_preview();
    }
    /// 0x443350/0x43c8e0 retain the enabled pressed child until release.
    pub fn enabled_cursor_hover(&self) -> bool {
        let captured = self.button_down
            && (self.pressed.is_some_and(|p| self.click_target(p).is_some())
                || self.slider_capture.is_some());
        !self.close
            && (captured
                || self
                    .pointer
                    .is_some_and(|p| self.click_target(p).is_some() || self.track_hover(p)))
    }
    /// 0x432920 accepts a hit over an enabled slider's whole bounds and asks
    /// for the interactive cursor; the track press itself stays silent
    /// (43f510), so this is separate from `click_target`.
    fn track_hover(&self, p: [f32; 2]) -> bool {
        if self.placement_choices_pending
            || self.placement_pending.is_some()
            || self.message.is_some()
        {
            return false;
        }
        match self.step {
            1 => {
                self.business_scroll_maximum() > 0
                    && hit(ui::slider_track(BUSINESS_SCROLL, true), p)
            }
            3 if self.kind != 2 => {
                [FLOOR_SLIDER, STYLE_SLIDER]
                    .into_iter()
                    .enumerate()
                    .any(|(slider, bounds)| {
                        self.design_slider_enabled(slider) && hit(slider_track(bounds), p)
                    })
            }
            _ => false,
        }
    }
    /// Native generic 443360 press latch for the builder's 43ed20 children.
    /// List rows (43ec30), text captions (43e9a0), and 43f510 tracks are silent.
    pub fn pointer_click_cue(&mut self) -> bool {
        if !self.button_down || self.slider_capture.is_some() {
            self.click_latch = None;
            return false;
        }
        let target = self.pointer.and_then(|p| self.click_target(p));
        if target == self.click_latch {
            return false;
        }
        self.click_latch = target;
        target.is_some()
    }
    fn click_target(&self, p: [f32; 2]) -> Option<u8> {
        if self.placement_choices_pending || self.placement_pending.is_some() {
            return None;
        }
        if hit(CANCEL, p) {
            return Some(0);
        }
        if self.message.is_some() {
            return None;
        }
        if hit(ACCEPT, p) && self.can_confirm() {
            return Some(1);
        }
        if let Some(i) = STEPS.iter().take(self.step).position(|r| hit(*r, p)) {
            return Some(2 + i as u8);
        }
        if let Some(i) = STEP_BACK.iter().take(self.step).position(|r| hit(*r, p)) {
            return Some(6 + i as u8);
        }
        if let Some(i) = self.completed_choice_at(p) {
            return Some(21 + i as u8);
        }
        match self.step {
            0 => self
                .type_at(p)
                .filter(|&i| {
                    !self.type_businesses[i].is_empty()
                        && (self.tutorial_build_type == -1 || self.tutorial_build_type == i as i32)
                })
                .map(|i| 9 + i as u8),
            1 => {
                if hit(BUSINESS_UP, p) {
                    Some(12)
                } else if hit(BUSINESS_DOWN, p) {
                    Some(13)
                } else {
                    None
                }
            }
            3 if self.kind != 2 => {
                if let Some(i) = QUALITY.iter().position(|r| hit(*r, p)) {
                    return Some(14 + i as u8);
                }
                for (slider, bounds) in [FLOOR_SLIDER, STYLE_SLIDER].into_iter().enumerate() {
                    if self.design_slider_enabled(slider)
                        && let Some(side) = slider_arrows(bounds).iter().position(|r| hit(*r, p))
                    {
                        return Some(17 + slider as u8 * 2 + side as u8);
                    }
                }
                None
            }
            _ => None,
        }
    }
    fn design_slider_enabled(&self, slider: usize) -> bool {
        if slider == 0 {
            self.business
                .and_then(|id| self.context.catalog.row(id as usize))
                .is_some_and(|row| word(row, 0x44) > word(row, 0x48))
        } else {
            self.design_count() > 1
        }
    }
    fn sample_captured_slider(&mut self) {
        let (Some(slider), Some(p)) = (self.slider_capture, self.pointer) else {
            return;
        };
        if slider == 2 && self.step == 1 {
            let maximum = self.business_scroll_maximum() as i32;
            let value =
                ui::slider_selection(ui::slider_track(BUSINESS_SCROLL, true), p[1], maximum, true)
                    as usize;
            if value != self.scroll {
                self.scroll = value;
                self.dirty = true;
            }
            return;
        }
        if self.step != 3 || self.kind == 2 || !self.design_slider_enabled(slider) {
            return;
        }
        if slider == 0 {
            let row = self
                .context
                .catalog
                .row(self.business.unwrap() as usize)
                .unwrap();
            let min = word(row, 0x48) as i32;
            let max = word(row, 0x44) as i32;
            let value = min + slider_selection(slider_track(FLOOR_SLIDER), p[0], max - min);
            if value != self.height {
                self.height = value;
                self.changed();
            }
        } else {
            let count = self.design_count();
            if count == 0 {
                return;
            }
            let value = slider_selection(slider_track(STYLE_SLIDER), p[0], count as i32 - 1);
            if value != self.choices[self.quality] {
                self.choices[self.quality] = value;
                self.changed();
            }
        }
    }
    fn business_scroll_maximum(&self) -> usize {
        // 431ba0 -> 4326d0 sets max(column rows) - visible rows + 1.
        // The inclusive maximum leaves one empty slot after the final row;
        // 432360 permits it for both the arrows and the wheel.
        ui::list_slider_extent(self.display_rows.len(), BUSINESS_ROWS) as usize
    }
    fn captured_scroll_arrow(&self) -> Option<i32> {
        if self.step != 1 || self.message.is_some() || !self.button_down {
            return None;
        }
        let origin = self.pressed?;
        if hit(BUSINESS_UP, origin) {
            Some(1)
        } else if hit(BUSINESS_DOWN, origin) {
            Some(-1)
        } else {
            None
        }
    }
    pub fn held_update(&mut self) {
        if self.close || self.placement_choices_pending || self.placement_pending.is_some() {
            self.scroll_repeat.cancel();
        } else if let Some(delta) = self.captured_scroll_arrow()
            // 0x443360 advances the captured child's count even off-arrow.
            && self.scroll_repeat.held()
            && self.pointer.is_some_and(|p| hit(BUSINESS_UP, p) || hit(BUSINESS_DOWN, p))
        {
            // 0x432360 accepts either arrow's bounds, retaining the sender.
            self.scroll(delta);
        }
        self.refresh_business_preview();
    }
    pub fn scroll(&mut self, delta: i32) {
        if self.step == 1 {
            self.scroll = (self.scroll as i64 - i64::from(delta))
                .clamp(0, self.business_scroll_maximum() as i64) as usize;
            self.dirty = true;
            self.refresh_business_preview();
        }
    }
    /// True when the Build Planner is on Step 2 (7x7 lot footprint placement).
    pub fn is_grid_step(&self) -> bool {
        self.step == 2
    }
    /// Center of the Accept/Build checkmark button in logical `640x480` space
    /// when a valid building quote can be confirmed.
    pub fn accept_button_center(&self) -> Option<[f32; 2]> {
        self.can_confirm()
            .then(|| [(ACCEPT[0] + ACCEPT[2]) * 0.5, (ACCEPT[1] + ACCEPT[3]) * 0.5])
    }
    /// Step across the projected 7x7 block lot grid along screen-space direction
    /// `(dx, dy)` (`+dx = right`, `+dy = down`) for controller D-Pad snapping,
    /// returning the target cell center in logical `640x480` coordinates.
    pub fn grid_step_target(&self, dx: i32, dy: i32) -> Option<[f32; 2]> {
        if self.step != 2 || (dx == 0 && dy == 0) {
            return None;
        }
        let grid = self.grid.as_ref()?;
        let centers = build_panel::cell_centers(grid);
        let cur_idx = self
            .pointer
            .and_then(|p| {
                build_panel::nearest_cell(&centers, p.map(|v| (v * 2.) as i32))
                    .ok()
                    .flatten()
            })
            .unwrap_or(3 * 7 + 3) as usize;
        let cur_x = (cur_idx / 7) as i32;
        let cur_y = (cur_idx % 7) as i32;
        let origin = centers[cur_idx];
        let dir = [dx as f32, dy as f32];
        let mut best_idx = cur_idx;
        let mut best_score = 0.0f32;
        for (ox, oy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let nx = cur_x + ox;
            let ny = cur_y + oy;
            if !(0..7).contains(&nx) || !(0..7).contains(&ny) {
                continue;
            }
            let ni = (nx * 7 + ny) as usize;
            let vx = centers[ni][0] - origin[0];
            let vy = centers[ni][1] - origin[1];
            let len = (vx * vx + vy * vy).sqrt();
            if len <= 1e-4 {
                continue;
            }
            let score = (vx * dir[0] + vy * dir[1]) / len;
            if score > best_score {
                best_score = score;
                best_idx = ni;
            }
        }
        let target = centers[best_idx];
        Some([target[0] * 0.5, target[1] * 0.5])
    }
    /// Controller bumper adjustment inside the Build Planner: scrolls the
    /// business list on Step 1, or steps floors (or style when floors are
    /// disabled) on Step 3.
    pub fn adjust_with_bumpers(&mut self, delta: i32) -> bool {
        if delta == 0
            || self.message.is_some()
            || self.placement_choices_pending
            || self.placement_pending.is_some()
        {
            return false;
        }
        match self.step {
            1 => {
                self.scroll(-delta);
                true
            }
            3 if self.kind != 2 => {
                if self.design_slider_enabled(0) {
                    if let Some(row) = self
                        .business
                        .and_then(|id| self.context.catalog.row(id as usize))
                    {
                        let min = word(row, 0x48) as i32;
                        let max = word(row, 0x44) as i32;
                        let next = (self.height + delta).clamp(min, max);
                        if next != self.height {
                            self.height = next;
                            self.changed();
                            return true;
                        }
                    }
                    // Never silently bleed from Floors into Style at min/max.
                    return false;
                }
                self.adjust_style_with_dpad(delta)
            }
            _ => false,
        }
    }
    /// Cycles the building style variant on Step 3 (via D-Pad Left/Right).
    pub fn adjust_style_with_dpad(&mut self, delta: i32) -> bool {
        if delta == 0
            || self.step != 3
            || self.kind == 2
            || self.message.is_some()
            || self.placement_choices_pending
            || self.placement_pending.is_some()
            || !self.design_slider_enabled(1)
        {
            return false;
        }
        let count = self.design_count() as i32;
        if count > 1 {
            let next = (self.choices[self.quality] + delta).rem_euclid(count);
            if next != self.choices[self.quality] {
                self.choices[self.quality] = next;
                self.changed();
                return true;
            }
        }
        false
    }
    /// Controller `B` ("Back" / "Cancel"): steps back one stage (`3 -> 2 -> 1 -> 0`)
    /// using the native `previous_step` reset, or cancels and closes on step 0 /
    /// when a blocking message is shown.
    pub fn step_back_or_cancel(&mut self) -> bool {
        self.drag = None;
        self.slider_capture = None;
        self.pressed = None;
        if self.message.is_some() || self.step == 0 {
            self.restore_property_mode = true;
            self.close = true;
            return true;
        }
        let step = self.step - 1;
        self.release_reservation();
        self.step = step;
        if step == 1 {
            self.enter_use_stage();
        }
        if step == 2 {
            self.plate_cells = PlateCells::default();
        }
        self.quote = None;
        self.reset_preview();
        if step == 2 {
            self.tutorial_activated = Some(89);
        }
        true
    }
    // 424600 refreshes the commodity list from the current use row every service.
    fn refresh_business_preview(&mut self) {
        if self.step == 1 {
            let next = self.hovered_business();
            if self.preview_business != next {
                self.preview_business = next;
                self.dirty = true;
            }
        }
    }
    /// Route wheel input through the same tutorial gate as the list widgets.
    pub fn scroll_input(&mut self, delta: i32, blocked: bool, list_enabled: bool) {
        if !blocked
            || list_enabled
                && self.message.is_none()
                && self
                    .pointer
                    .is_some_and(|p| hit(BUSINESS_LIST, p) || hit(BUSINESS_SCROLL, p))
        {
            self.scroll(delta);
        }
    }
    fn hovered_business(&self) -> Option<u32> {
        let p = self.pointer?;
        self.display_rows
            .get(self.scroll + business_row(p)?)
            .and_then(|row| row.business())
    }
    pub fn request(&self) -> Result<Request, String> {
        if self.close {
            return Err("Planning has closed".into());
        }
        let business = self.business.ok_or("Planning business unselected")?;
        let rectangle = self.rectangle.ok_or("Planning footprint unselected")?;
        let form = build_panel::Form {
            category: self.context.category as i32,
            rectangle,
            height: self.height,
            quality: self.quality,
            choices: self.choices,
            variants: self.styles.qualities[self.quality].clone(),
            kind: self.kind,
            business,
            displayed_quote: self.quote.as_ref().map_or(0., |quote| quote.total),
        };
        form.request(false, true, true)?
            .map_err(|e| format!("Planning form: {e:?}"))
    }
    /// The quote for the current form has been asked for or is on its way.
    /// 0x424170 quotes inside the edit call, so the original has no such
    /// moment; here the cost line is empty for it.
    pub fn quote_pending(&self) -> bool {
        self.step == 3 && (self.needs_quote || self.pending.is_some())
    }
    /// Accept is live once the amount of the current form has been returned.
    /// In the original Accept can only meet the amount on screen, so a click
    /// while the line is still empty must not queue a build that would then be
    /// charged at a price the player has not seen: it is not accepted, and the
    /// button is drawn disabled meanwhile.
    pub fn can_confirm(&self) -> bool {
        !self.close && self.step == 3 && self.request().is_ok() && !self.quote_pending()
    }
    pub fn take_build_request(&mut self) -> Result<Option<(Request, bool)>, String> {
        if self.step != 3 {
            self.submit = false;
            return Ok(None);
        }
        if self.close || self.pending.is_some() || (!self.needs_quote && !self.submit) {
            return Ok(None);
        }
        let submit = self.submit && self.can_submit();
        if self.submit && !self.needs_quote && self.quote_matches_request() && !submit {
            self.submit = false;
            return Ok(None);
        }
        let form = self.request()?;
        self.quote_request = Some(form.clone());
        self.needs_quote = false;
        if submit {
            self.submit = false;
        }
        Ok(Some((form, submit)))
    }
    pub fn can_submit(&self) -> bool {
        self.step == 3
            && !self.needs_quote
            && self.pending.is_none()
            && self.quote.as_ref().is_some_and(BuildInspection::acceptable)
            && self.quote_matches_request()
    }
    pub fn quote_matches_request(&self) -> bool {
        let (Ok(mut request), Some(mut quoted)) = (self.request(), self.quote_request.clone())
        else {
            return false;
        };
        // The quote is reply metadata, not part of the selected building.
        // Receiving a price must not invalidate the request that produced it.
        request.displayed_quote = 0.;
        quoted.displayed_quote = 0.;
        request == quoted
    }
    fn enter_use_stage(&mut self) {
        // 0x423900 always repopulates through 0x4229f0, including back
        // controls. A single listed use immediately enters footprint selection.
        self.display_rows = display_rows_for(&self.context, self.kind, &self.businesses)
            .expect("validated planning catalog");
        self.scroll = 0;
        // 0x420d00 clears the list highlight, not the retained catalog ID.
        // 0x4229f0 replaces that ID only when it auto-selects a sole use.
        self.preview_business = None;
        self.rectangle = None;
        self.step = 1;
        if self.display_rows.len() == 1 {
            self.business = self.display_rows[0].business();
            self.step = 2;
            self.plate_cells = PlateCells::default();
        }
    }
    /// One phase5 input service, including a stationary hold. The list handlers
    /// 0x42eae0/0x431c90 notify 0x424600 before release; consume this press so
    /// the newly displayed step cannot select a second row from the same hold.
    pub fn service_held(&mut self) -> bool {
        if !self.button_down
            || self.list_selected
            || self.close
            || self.message.is_some()
            || self.slider_capture.is_some()
            || self.placement_choices_pending
            || self.placement_pending.is_some()
        {
            return false;
        }
        let Some(p) = self.pointer else {
            return false;
        };
        match self.step {
            0 => {
                if let Some(kind) = self.type_at(p) {
                    self.list_selected = true;
                    self.dirty = true;
                    self.pressed = None;
                    let businesses = self.type_businesses[kind].clone();
                    if self.tutorial_build_type != -1 && self.tutorial_build_type != kind as i32 {
                        return false;
                    }
                    if !businesses.is_empty() {
                        self.kind = kind as u32;
                        self.businesses = businesses;
                        self.enter_use_stage();
                        self.quote = None;
                        self.reset_preview();
                        self.tutorial_activated = Some(86);
                        return true;
                    }
                }
            }
            1 => {
                if let Some(i) = business_row(p).map(|row| self.scroll + row)
                    && let Some(id) = self.display_rows.get(i).and_then(|row| row.business())
                {
                    self.list_selected = true;
                    self.dirty = true;
                    self.pressed = None;
                    self.tutorial_activated = Some(87);
                    if self.tutorial_build_use != -1
                        && self.tutorial_build_use != 999
                        && self.tutorial_build_use != i as i32
                    {
                        // Original 42505b returns after event87, without
                        // selecting this Use or advancing the form.
                        return true;
                    }
                    self.business = Some(id);
                    self.preview_business = Some(id);
                    self.step = 2;
                    self.plate_cells = PlateCells::default();
                    self.rectangle = None;
                    return true;
                }
            }
            _ => {}
        }
        false
    }
    pub fn cancel_press(&mut self) {
        self.scroll_repeat.cancel();
        self.dirty |=
            self.pressed.is_some() || self.slider_capture.is_some() || self.drag.is_some();
        self.button_down = false;
        self.pressed = None;
        self.list_selected = true;
        self.click_latch = None;
        self.slider_capture = None;
        self.drag = None;
    }
    /// Reports a completed panel widget activation. The base-plate drag and
    /// slider drags do not emit the generic UI click cue.
    pub fn mouse(&mut self, down: bool) -> bool {
        if self.close {
            return false;
        }
        let press = down && !self.button_down;
        self.button_down = down;
        if down {
            self.list_selected = false;
        }
        if !down {
            self.scroll_repeat.cancel();
            self.click_latch = None;
        }
        if self.placement_choices_pending || self.placement_pending.is_some() {
            return false;
        }
        if let Some(preview) = self.quote.as_ref().and_then(|quote| quote.preview.as_ref()) {
            self.model_variants = preview.model_variants;
        }
        let Some(p) = self.pointer else {
            self.pressed = None;
            self.drag = None;
            if !down {
                self.slider_capture = None;
            }
            return false;
        };
        self.dirty = true;
        if down {
            self.pressed = Some(p);
            if let Some(delta) = self.captured_scroll_arrow() {
                self.scroll_repeat.press();
                self.scroll(delta);
                return true;
            }
            if self.step == 1 && hit(ui::slider_track(BUSINESS_SCROLL, true), p) {
                self.slider_capture = Some(2);
                self.sample_captured_slider();
            }
            if self.step == 3 && self.kind != 2 && self.message.is_none() {
                // 0x420f20 leaves the radios in press mode (0x443360,
                // mode 2). 0x424600 restores the quality's stored design
                // and refreshes its preview immediately, even if released off it.
                if press && let Some(q) = QUALITY.iter().position(|r| hit(*r, p)) {
                    self.quality = q;
                    self.changed();
                    return true;
                }
                self.slider_capture =
                    [FLOOR_SLIDER, STYLE_SLIDER]
                        .iter()
                        .enumerate()
                        .position(|(slider, bounds)| {
                            self.design_slider_enabled(slider) && hit(slider_track(*bounds), p)
                        });
                self.sample_captured_slider();
            }
            if self.step == 2
                && !self.parent_hit(p)
                && let Some(grid) = &self.grid
            {
                self.drag = build_panel::nearest_cell(
                    &build_panel::cell_centers(grid),
                    p.map(|v| (v * 2.) as i32),
                )
                .ok()
                .flatten();
                if let Some(cell) = self.drag {
                    self.plate_cells.press(cell);
                }
                self.held_plate = None;
                self.plate_alpha = 0x80;
                self.plate_delta = 0x20;
            }
            return false;
        }
        if self.slider_capture.take().is_some() {
            self.pressed = None;
            return false;
        }
        let Some(origin) = self.pressed.take() else {
            return false;
        };
        if hit(CANCEL, p) && hit(CANCEL, origin) {
            self.restore_property_mode = true;
            self.close = true;
            return true;
        }
        if self.message.is_some() {
            return false;
        }
        if hit(ACCEPT, p) && hit(ACCEPT, origin) && self.can_confirm() {
            self.submit = true;
            self.tutorial_activated = Some(97);
            return true;
        }
        let previous_step = STEPS
            .iter()
            .position(|r| hit(*r, p) && hit(*r, origin))
            .or_else(|| STEP_BACK.iter().position(|r| hit(*r, p) && hit(*r, origin)))
            .or_else(|| {
                self.completed_choice_at(p)
                    .filter(|&step| self.completed_choice_at(origin) == Some(step))
            });
        if let Some(step) = previous_step
            && step < self.step
        {
            self.release_reservation();
            self.step = step;
            if step == 1 {
                self.enter_use_stage();
            }
            if step == 2 {
                // 0x423a2a: re-entering step 3 resets the drag cells.
                self.plate_cells = PlateCells::default();
            }
            self.quote = None;
            self.reset_preview();
            // 0x4249f6..0x424a14 routes the circle, region and arrow to
            // 0x424f23: reset, enter footprint selection, then tutorial89.
            // Type/use back controls emit no tutorial callback.
            if step == 2 {
                self.tutorial_activated = Some(89);
            }
            return true;
        }
        match self.step {
            0 | 1 => (),
            2 => {
                if let (Some(first), Some(grid)) = (self.drag.take(), &self.grid)
                    && !self.parent_hit(p)
                    && let Ok(Some(last)) = build_panel::nearest_cell(
                        &build_panel::cell_centers(grid),
                        p.map(|v| (v * 2.) as i32),
                    )
                {
                    self.plate_cells = PlateCells { first, last };
                    let rectangle = self.plate_cells.rectangle();
                    if self.footprint_allowed(rectangle) {
                        self.rectangle = Some(rectangle);
                        self.height = word(
                            self.context
                                .catalog
                                .row(self.business.unwrap() as usize)
                                .unwrap(),
                            0x48,
                        ) as i32;
                        self.quality = 0;
                        self.quote = None;
                        self.needs_quote = false;
                        // Original424010 generates all three authoritative
                        // design choices before event88 and the stage3 switch.
                        self.placement_choices_pending = true;
                    } else {
                        // The original clears the plate and stays at step 3
                        // with no message (0x4c3748); the row keeps the size.
                        let [x0, y0, x1, y1] = rectangle;
                        eprintln!(
                            "Build planner: {} x {} footprint outside business limits",
                            x1 - x0 + 1,
                            y1 - y0 + 1
                        );
                    }
                }
            }
            3 => {
                if self.kind == 2 {
                    return false;
                }
                if self.design_slider_enabled(0)
                    && let Some(delta) = slider_arrow_step(FLOOR_SLIDER, p, origin)
                {
                    let row = self
                        .context
                        .catalog
                        .row(self.business.unwrap() as usize)
                        .unwrap();
                    let min = word(row, 0x48) as i32;
                    let max = word(row, 0x44) as i32;
                    let height = (self.height + delta).clamp(min, max);
                    if height == self.height {
                        return true;
                    }
                    self.height = height;
                    self.changed();
                    return true;
                }
                let floor_track = slider_track(FLOOR_SLIDER);
                if self.design_slider_enabled(0) && hit(floor_track, p) && hit(floor_track, origin)
                {
                    let row = self
                        .context
                        .catalog
                        .row(self.business.unwrap() as usize)
                        .unwrap();
                    let min = word(row, 0x48) as i32;
                    let max = word(row, 0x44) as i32;
                    let height = min + slider_selection(floor_track, p[0], max - min);
                    if height == self.height {
                        return true;
                    }
                    self.height = height;
                    self.changed();
                    return true;
                }
                if self.design_slider_enabled(1)
                    && let Some(delta) = slider_arrow_step(STYLE_SLIDER, p, origin)
                {
                    let count = self.design_count();
                    if count == 0 {
                        return false;
                    }
                    let max = count.saturating_sub(1) as i32;
                    let choice = (self.choices[self.quality] + delta).clamp(0, max);
                    if choice == self.choices[self.quality] {
                        return false;
                    }
                    self.choices[self.quality] = choice;
                    self.changed();
                    return true;
                }
                let style_track = slider_track(STYLE_SLIDER);
                if self.design_slider_enabled(1) && hit(style_track, p) && hit(style_track, origin)
                {
                    let count = self.design_count();
                    if count == 0 {
                        return false;
                    }
                    let choice =
                        slider_selection(style_track, p[0], count.saturating_sub(1) as i32);
                    if choice == self.choices[self.quality] {
                        return false;
                    }
                    self.choices[self.quality] = choice;
                    self.changed();
                    return true;
                }
            }
            _ => {}
        }
        false
    }
    fn changed(&mut self) {
        self.needs_quote = true;
        self.quote = None;
        self.reset_preview();
    }
}

fn diagnostic_preview(
    renderer: &Renderer,
    camera: [f32; 16],
    fog: Option<openmt2001::render::EyeFog>,
    building: &openmt2001::scene::SceneBuilding,
) -> Result<PreparedScene, String> {
    let layers = openmt2001::geometry::prepare(&building.layers);
    let facade = openmt2001::geometry::facade_positions(&layers);
    let roof = openmt2001::roof::mesh(&layers);
    let mut surface = Surface::solid();
    let mut emit = |positions: &[[f32; 3]], triangle: [u32; 3]| {
        for index in building.local_triangle(triangle) {
            let [x, y, z] = building.local_position(positions[index as usize]);
            surface.vertices.push([
                x + building.center[0],
                y,
                -z + building.center[1],
                0.3,
                0.95,
                0.4,
                0.,
                0.,
            ]);
            surface.alpha.push(150);
        }
    };
    for quad in 0..facade.len() / 4 {
        for triangle in [[0, 1, 3], [0, 3, 2]] {
            emit(&facade, triangle.map(|i| i + quad as u32 * 4));
        }
    }
    for triangle in roof.triangles {
        emit(&roof.positions, triangle);
    }
    let mut draw = surface.draw();
    draw.mode = openmt2001::render::SurfaceMode::StaticLit;
    renderer.prepare(&[draw], camera, fog)
}

#[cfg(test)]
fn verify_native_retail_rows(state: &State, data: &[u8]) {
    assert_eq!(&data[..8], b"MTPLROW1");
    let fixture_word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    assert_eq!(fixture_word(40), 0x037f);
    let count = fixture_word(44) as usize;
    assert_eq!(count, state.display_rows.len());
    let mut at = 48;
    for (index, row) in state.display_rows.iter().enumerate() {
        let actual = match row {
            BusinessRow::Heading(id) => (1, *id, u32::MAX),
            BusinessRow::Separator => (2, 0, u32::MAX),
            BusinessRow::Business(id) => (
                2,
                word(state.context.catalog.row(*id as usize).unwrap(), 4),
                *id,
            ),
        };
        assert_eq!(
            actual,
            (fixture_word(at), fixture_word(at + 4), fixture_word(at + 8)),
            "native retail row {index}"
        );
        at += 12;
    }
    let green_count = fixture_word(at) as usize;
    at += 4;
    assert_eq!(green_count, 2);
    for _ in 0..green_count {
        let current = fixture_word(at) as usize;
        let scroll = fixture_word(at + 4) as usize;
        let visible = current - 1 - scroll;
        assert!(matches!(
            state.display_rows[current - 1],
            BusinessRow::Heading(_)
        ));
        let (actual, color) =
            business_heading_band(state.display_rows[current - 1], visible).unwrap();
        for (axis, value) in actual.into_iter().enumerate() {
            // This isolated row probe used gap0 too. Apply the live
            // planner's 42311b/423124 gap2 to the captured heading position.
            let mut expected = f32::from_bits(fixture_word(at + 8 + axis * 4));
            if axis == 1 || axis == 3 {
                expected += (visible + 1) as f32 * 2.;
            }
            assert_eq!(
                value.to_bits(),
                expected.to_bits(),
                "native green axis {axis}"
            );
        }
        assert_eq!(fixture_word(at + 24), color);
        at += 28;
    }
    assert_eq!(at, data.len());
}

#[cfg(test)]
fn verify_native_list_color(assets: &Assets, data: &[u8]) {
    assert_eq!(&data[..8], b"MTPLCOL1");
    let word_at = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    assert_eq!(word_at(40), 9);
    assert_eq!(word_at(44), assets.text_colors[9]);
    assert_eq!(assets.text_colors[9], 0xff6ed1e1);
    let mut at = 48;
    for offset in [0x13c, 0x2f0] {
        assert_eq!(word_at(at), offset);
        assert_eq!(word_at(at + 4), 3);
        assert_eq!(&data[at + 8..at + 11], &[9; 3]);
        at += 11;
    }
    assert_eq!(at, data.len());
}

#[cfg(test)]
pub fn verify_live_context(
    context: Context,
    scene: &mut openmt2001::render_scene::Scene,
    inspect: impl FnMut(Request) -> BuildInspection,
    mut placement: impl FnMut() -> [i32; 3],
) {
    #[cfg(not(feature = "capture"))]
    let _ = &mut placement;
    let mut inspect = inspect;
    let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
    let executable = read("OPENMT2001_EXE");
    let image = openmt2001::pe::PeImage::parse(&executable).unwrap();
    let board = openmt2001::board::Board::from_v14(&image).unwrap();
    let block = board
        .blocks
        .iter()
        .find(|b| b.id == context.category)
        .unwrap();
    let mut control = crate::navigation::block_entry([block.center[0], 0., block.center[1]]);
    let (eye, target) = control.tick([false; 4]);
    let camera = openmt2001::flyby::CameraSample {
        eye,
        target,
        up: [0., 1., 0.],
        vertical_fov: 45.,
    };
    scene.reframe(camera).unwrap();
    let directory = read("OPENMT2001_ARCHIVE_DIR");
    let archive = read("OPENMT2001_ARCHIVE_BIN");
    let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let parameter = openmt2001::fixtures::path("PARAMETERS");
    let installer = parameter.parent().unwrap().parent().unwrap();
    let exe_path = openmt2001::fixtures::path("EXE");
    let language = exe_path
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
            let s = &bytes[at..end];
            at = end;
            s
        })
        .collect::<Vec<_>>();
    let localized = crate::tooltip::localized_strings(installer, &strings).unwrap();
    let strings = localized.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let assets = Assets::load(&index, &archive, installer, &strings, &executable).unwrap();
    assert_eq!(assets.strings[2243], [4], "USA board currency is encoded $");
    // Each template keeps the player's own wording around its numbers.
    let filled = |id: usize, numbers: &[i32]| {
        let mut rest = strings[id];
        let mut text = Vec::new();
        for number in numbers {
            let at = rest.windows(2).position(|pair| pair == [5, b'D']).unwrap();
            text.extend_from_slice(&rest[..at]);
            text.extend(number.to_string().bytes().map(|b| b - 32));
            rest = &rest[at + 2..];
        }
        text.extend_from_slice(rest);
        text
    };
    assert!(!strings[1521].is_empty());
    assert_eq!(assets.strings[1521], strings[1521]);
    for id in [1524, 1525] {
        assert_eq!(
            formatted_integer(&assets.strings[id], 12).unwrap(),
            filled(id, &[12])
        );
    }
    assert_eq!(
        formatted_pair(&assets.strings[1519], 2, 9).unwrap(),
        filled(1519, &[2, 9]),
        "native current-of-total caption stays localized"
    );
    let mut state = assets.open(context).unwrap();
    #[cfg(feature = "capture")]
    if openmt2001::fixtures::optional("PLANNER_CAPTURE").is_some() {
        let output = openmt2001::fixtures::scratch("PLANNER_TYPES_CAPTURE");
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        for landlord in [0, state.context.current_owner] {
            let mut context = state.context.clone();
            context.category_record[5] = landlord;
            let mut panel = assets.open(context).unwrap();
            assets.prepare(&renderer, &mut panel).unwrap();
            crate::capture_test::capture_scene_overlays_at_size(
                &renderer,
                scene,
                &[panel.prepared.as_ref().unwrap()],
                &output
                    .join(format!("owner-{landlord}.png"))
                    .to_string_lossy(),
                [1024, 768],
            );
        }
    }
    if let Some(path) = openmt2001::fixtures::optional("NATIVE_PLANNER_LIST_COLOR") {
        verify_native_list_color(&assets, &std::fs::read(path).unwrap());
    }
    if let Some(path) = openmt2001::fixtures::optional("NATIVE_PLANNER_ROWS") {
        verify_native_retail_rows(&state, &std::fs::read(path).unwrap());
    }
    assert_eq!(
        state.type_businesses[1],
        [42],
        "city-owned district excludes Hotel"
    );
    assert_eq!(state.type_businesses[2], [44]);
    assert!(
        !state.type_businesses[0].contains(&43),
        "native Hotel row 43 requires a separate group-owned path"
    );
    assert!(!state.businesses.is_empty());
    // The native 32-row commodity table is indexed by product ID, but its
    // localized text IDs are deliberately not in product-ID order.
    for (id, full, short) in [(3, 1062, 1094), (17, 1077, 1109)] {
        let row = &state.context.commodities[id];
        assert_eq!(
            &row[..12],
            image.at(0x53be98 + id as u32 * 0x1c, 12).unwrap()
        );
        assert_eq!(word(row, 0), id as u32);
        assert_eq!(word(row, 4), full);
        assert_eq!(word(row, 8), short);
    }
    assert_eq!(state.context.catalog.row(39).unwrap()[0x4c], 1);
    assert_eq!(state.context.products[39][0][0], 17);
    assert_eq!(state.context.provides_text_ids(39).unwrap(), [1077]);
    let click = |state: &mut State, p: [i32; 2]| {
        state.pointer(Some(p));
        let pressed = state.mouse(true);
        let held = state.service_held();
        state.mouse(false) || held || pressed
    };
    // Fresh category 33 and its entire district are city-owned. Exercise
    // player-owned lists separately from the live worker's unchanged city.
    let identity = word(&state.context.category_record, 0x8c) as usize;
    let members = assets.special_residential_groups[identity];
    assert_eq!(members, [27, 23, 33, -1]);
    assert_eq!(state.context.category_record[5], 0);
    assert!(
        members
            .into_iter()
            .filter(|&id| id != -1)
            .all(|id| state.context.category_owners[id as usize] == 0)
    );
    for (landlord, other, expected) in [
        (0, 0, false),
        (1, 1, true),
        (2, 2, true),
        (1, 0, false),
        (1, 2, false),
    ] {
        let mut context = state.context.clone();
        context.category_record[5] = landlord;
        for id in members.into_iter().filter(|&id| id != -1) {
            context.category_owners[id as usize] = landlord;
        }
        context.category_owners[23] = other;
        let mut list = assets.open(context).unwrap();
        assert_eq!(
            list.type_businesses[1].contains(&43),
            expected,
            "residential hotel list for landlord {landlord}, other owner {other}"
        );
        assert!(click(&mut list, [196, 122]));
        if expected {
            assert_eq!(list.step, 1, "two residential choices retain list stage");
            let row = list.businesses.iter().position(|&id| id == 43).unwrap();
            assert!(click(&mut list, business_row_points().nth(row).unwrap()));
            assert_eq!(list.business, Some(43));
        } else {
            assert_eq!(list.business, Some(42));
        }
        assert_eq!(list.step, 2);
    }
    let mut unavailable = state.context.clone();
    unavailable.category_record[5] = 1;
    for id in members.into_iter().filter(|&id| id != -1) {
        unavailable.category_owners[id as usize] = 1;
    }
    unavailable.catalog.row_mut(43).unwrap()[0x30] = 0;
    assert!(!assets.open(unavailable).unwrap().type_businesses[1].contains(&43));
    let mut inactive = state.context.clone();
    inactive.player_active = false;
    let mut exited = assets.open(inactive).unwrap();
    assert!(exited.close);
    assert!(!exited.mouse(true));
    assert!(exited.request().is_err());
    assert!(!state.can_submit());
    // Original 424f71 chooses kinds 1/2. This city's single residential and
    // landscape entries advance directly to the lot-drag stage.
    for (kind, business, window, screen, point) in [
        (1, 42, [960, 720], [147., 91.5], [196, 122]),
        (2, 44, [1280, 720], [307., 108.], [196, 144]),
    ] {
        // Exercise the Landscape UI with an owned snapshot, as the original
        // step-1 list admits it only for the block's landlord.
        state.context.category_record[5] = if kind == 2 {
            state.context.current_owner
        } else {
            0
        };
        #[cfg(feature = "capture")]
        let capture_kind = format!("type{kind}");
        let mapped = crate::intro::internal_pointer(
            screen,
            window,
            crate::render_settings::FrameLayout::Pillarbox,
        )
        .unwrap();
        assert_eq!(mapped, point, "visible native type row maps to its hitbox");
        assert!(click(&mut state, mapped));
        assert_eq!(state.kind, kind);
        assert_eq!(state.business, Some(business));
        assert_eq!(state.step, 2);
        state
            .project_grid(
                camera,
                block.center,
                [1280., 960.],
                crate::render_settings::FrameLayout::Stretch,
                [1280, 960],
            )
            .unwrap();
        #[cfg(feature = "capture")]
        let typed_capture = std::env::var("OPENMT2001_PLANNER_CAPTURE")
            .ok()
            .map(|prefix| {
                let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
                if cfg!(windows) {
                    descriptor.backends = wgpu::Backends::DX12;
                }
                let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
                (prefix, renderer)
            });
        #[cfg(feature = "capture")]
        let sidewalk_capture = typed_capture.as_ref().map(|(_, renderer)| {
            let sidewalk_assets = crate::block_sidewalk_labels::Assets::load(
                &index,
                &archive,
                installer,
                &board.blocks,
                &crate::block_sidewalk_labels::load_style(&image, installer).unwrap(),
            )
            .unwrap();
            sidewalk_assets.prepare(renderer, scene).unwrap().0
        });
        let row = *state.context.catalog.row(business as usize).unwrap();
        let centers = build_panel::cell_centers(state.grid.as_ref().unwrap());
        let occupied = state.context.category_record[0x9c..0xcd]
            .try_into()
            .unwrap();
        let build_bytes = read("OPENMT2001_BUILD_FILE");
        let file = openmt2001::build_file::BuildFile::parse(&build_bytes).unwrap();
        let mut lot = None;
        'lots: for w in 1..=6u32 {
            for h in 1..=6u32 {
                if w * h < word(&row, 0x38)
                    || w * h > word(&row, 0x3c)
                    || w.max(h) > word(&row, 0x40)
                {
                    continue;
                }
                for x in 0..=7 - w {
                    for y in 0..=7 - h {
                        let rectangle =
                            [x as i32, y as i32, (x + w - 1) as i32, (y + h - 1) as i32];
                        if !openmt2001::building_pool::can_place(occupied, rectangle) {
                            continue;
                        }
                        let a = centers[(x * 7 + y) as usize];
                        let b = centers[((x + w - 1) * 7 + y + h - 1) as usize];
                        if state.parent_hit(a.map(|v| v * 0.5))
                            || state.parent_hit(b.map(|v| v * 0.5))
                        {
                            continue;
                        }
                        let spec = openmt2001::scene::BuildingSpec {
                            block: block.name.clone(),
                            lot: [x as u8, y as u8, w as u8, h as u8],
                            height: word(&row, 0x48) as u8,
                            kind: kind as u8,
                            variation: 0,
                            quality: 0,
                            businesses: vec![],
                        };
                        if openmt2001::scene::SceneBuilding::resolve(spec, &board, &file).is_ok() {
                            lot = Some((w, h, a, b));
                            break 'lots;
                        }
                    }
                }
            }
        }
        let (w, h, a, b) = lot.expect("original business has visible buildable model lot");
        state.pointer(Some(a.map(|v| v as i32)));
        state.mouse(true);
        state.pointer(Some(b.map(|v| v as i32)));
        #[cfg(feature = "capture")]
        if let Some((prefix, renderer)) = &typed_capture {
            assets.prepare(renderer, &mut state).unwrap();
            let plate = state.grid_overlay(renderer).unwrap().unwrap();
            crate::capture_test::capture_scene_world_overlays(
                renderer,
                scene,
                &[sidewalk_capture.as_ref().unwrap()],
                &[&plate, state.prepared.as_ref().unwrap()],
                &format!("{prefix}-{capture_kind}-2-grid.png"),
            );
        }
        state.mouse(false);
        assert!(state.take_placement_request());
        assert_eq!(state.step, 2);
        // This geometry/quote fixture deliberately selects original design0;
        // the native three-call RNG stream has a separate original oracle.
        state.apply_placement_choices([0; 3]);
        assert_eq!(state.step, 3);
        if kind != 2 {
            state.sync_model_variants(&build_bytes).unwrap();
            assert!(
                state.design_count() > 0,
                "stage3 style total is available before the worker quote"
            );
            assert!(
                state.quote.is_none(),
                "first adjustment frame precedes the worker quote"
            );
            #[cfg(feature = "capture")]
            if let Some((prefix, renderer)) = &typed_capture {
                assets.prepare(renderer, &mut state).unwrap();
                crate::capture_test::capture_scene_world_overlays(
                    renderer,
                    scene,
                    &[sidewalk_capture.as_ref().unwrap()],
                    &[state.prepared.as_ref().unwrap()],
                    &format!("{prefix}-{capture_kind}-3-before-quote.png"),
                );
            }
        }
        let request = state.request().unwrap();
        assert_eq!(
            (request.kind, request.business, request.size, request.height),
            (
                kind,
                business,
                [w as i32, h as i32],
                word(&row, 0x48) as i32
            )
        );
        let quote = inspect(request.clone());
        if kind != 2 {
            assert_eq!(
                state.model_variants,
                quote.preview.as_ref().unwrap().model_variants,
                "planning count and authoritative preview use the same original template search"
            );
        }
        assert!(
            quote.preview.is_some(),
            "type {kind} business {business} original model preview: placement={}, locked={}, affordable={}, request={:?}",
            quote.placement_allowed,
            quote.category_locked,
            quote.affordable,
            (
                request.origin,
                request.size,
                request.height,
                request.packed_model
            )
        );
        assert!(
            quote.allowed(),
            "type {kind} quote supports live submission"
        );
        state.quote_request = Some(request);
        state.quote = Some(quote);
        state.needs_quote = false;
        assert_eq!(
            state.request().unwrap().displayed_quote,
            state.quote.as_ref().unwrap().total,
            "confirmation retains the displayed preview price"
        );
        assert!(
            state.can_submit(),
            "type {kind} native Accept button is enabled"
        );
        #[cfg(feature = "capture")]
        if let Some((prefix, renderer)) = &typed_capture {
            state.dirty = true;
            assets.prepare(renderer, &mut state).unwrap();
            let selection = crate::selection::Assets::load(
                &openmt2001::pe::PeImage::parse(&executable).unwrap(),
                &index,
                &archive,
            )
            .unwrap();
            let build_file = read("OPENMT2001_BUILD_FILE");
            let suncols = read("OPENMT2001_SUNCOLS");
            state
                .preview(
                    renderer,
                    scene.camera,
                    scene.fog,
                    &selection,
                    PreviewFiles {
                        build_file: &build_file,
                        executable: &executable,
                        directory: &directory,
                        archive: &archive,
                        suncols: &suncols,
                        phase: 9,
                    },
                )
                .unwrap()
                .unwrap();
            let mut overlays = vec![state.preview_cache.as_ref().unwrap()];
            if let Some(marker) = state.preview_marker() {
                overlays.push(marker);
            }
            overlays.push(state.prepared.as_ref().unwrap());
            crate::capture_test::capture_scene_world_overlays(
                renderer,
                scene,
                &[sidewalk_capture.as_ref().unwrap()],
                &overlays,
                &format!("{prefix}-{capture_kind}-3-quoted.png"),
            );
        }
        let accept_screen = if window == [960, 720] {
            [105., 414.]
        } else {
            [265., 414.]
        };
        let accept = crate::intro::internal_pointer(
            accept_screen,
            window,
            crate::render_settings::FrameLayout::Pillarbox,
        )
        .unwrap();
        assert_eq!(accept, [140, 552]);
        assert!(
            click(&mut state, accept),
            "visible Accept completes kind {kind}"
        );
        assert!(state.submit);
        state.submit = false;
        assert!(click(&mut state, [34, 74]));
        assert_eq!(state.step, 0);
    }
    state.context.category_record[5] = 0;
    assert!(click(&mut state, [196, 100]));
    assert_eq!(state.step, 1);
    let business_count = state.display_rows.len();
    assert_eq!(state.display_rows[0], BusinessRow::Heading(1526));
    let separator = state
        .display_rows
        .iter()
        .position(|row| *row == BusinessRow::Separator)
        .unwrap();
    assert_eq!(
        state.display_rows[separator + 1],
        BusinessRow::Heading(1527)
    );
    assert_eq!(business_count, state.businesses.len() + 3);
    assert_eq!(state.preview_business, None);
    assert!(
        !click(&mut state, business_row_points().next().unwrap()),
        "Retail group heading cannot select a business"
    );
    assert_eq!(state.step, 1);
    #[cfg(feature = "capture")]
    if let Ok(prefix) = std::env::var("OPENMT2001_PLANNER_CAPTURE") {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        assets.prepare(&renderer, &mut state).unwrap();
        crate::capture_test::capture(
            &renderer,
            state.prepared.as_ref(),
            scene,
            &format!("{prefix}-1-retail-initial.png"),
        );
    }
    assert!(business_count > BUSINESS_ROWS);
    assert!(click(&mut state, [356, 312]));
    assert_eq!(state.scroll, 1, "down arrow advances the business list");
    assert!(click(&mut state, [356, 160]));
    assert_eq!(state.scroll, 0, "up arrow reverses the business list");
    state.scroll(-100);
    assert_eq!(state.scroll, business_count - BUSINESS_ROWS + 1);
    state.pointer(Some(business_row_points().last().unwrap()));
    assert_eq!(state.hovered_business(), None, "final slot is empty");
    state.pointer(Some(business_row_points().nth(BUSINESS_ROWS - 2).unwrap()));
    assert_eq!(
        state.hovered_business(),
        state.display_rows.last().and_then(|row| row.business())
    );
    state.scroll(100);
    assert_eq!(state.scroll, 0);
    state.scroll = separator - 5;
    assert!(
        !click(&mut state, business_row_points().nth(5).unwrap()),
        "blank separator cannot select a business"
    );
    assert_eq!(state.step, 1);
    state.scroll = 0;
    // Original 43ec30 list selection does not emit the generic 443360 cue.
    state.pointer(Some(business_row_points().next().unwrap()));
    assert!(!state.mouse(true));
    assert!(!state.pointer_click_cue());
    state.pointer(Some([700, 700]));
    assert!(!state.pointer_click_cue());
    assert!(!state.mouse(false));
    state.pointer(Some([360, 200]));
    assert!(!state.mouse(true));
    state.pointer(Some([360, 600]));
    assert_eq!(state.scroll, business_count - BUSINESS_ROWS + 1);
    state.pointer = Some([180., 100.]);
    assert!(!state.mouse(false));
    assert_eq!(
        state.scroll,
        business_count - BUSINESS_ROWS + 1,
        "scrollbar release preserves last held sample"
    );
    state.scroll(100);
    // A release over a list row after pressing elsewhere must not select it.
    state.pointer(Some([196, 116]));
    state.mouse(true);
    state.pointer(Some(business_row_points().next().unwrap()));
    assert!(!state.mouse(false));
    assert_eq!(state.step, 1);
    assert_eq!(
        state.hovered_business(),
        None,
        "the Day heading is not a business"
    );
    assert!(click(&mut state, business_row_points().nth(1).unwrap()));
    assert_eq!(state.step, 2);
    // The retained completed-stage circle remains clickable under both
    // window transforms while the base-plate drag stage is open.
    for (size, screen) in [([960, 720], [25.5, 99.]), ([1280, 720], [185.5, 99.])] {
        let pointer = crate::intro::internal_pointer(
            screen,
            size,
            crate::render_settings::FrameLayout::Pillarbox,
        )
        .unwrap();
        state.pointer(Some(pointer));
        assert!(!state.mouse(true));
        assert!(state.mouse(false));
        assert_eq!(state.step, 1);
        state.step = 2;
    }
    // The constructor's second back-arrow widget returns to business choice.
    assert!(click(&mut state, [350, 158]));
    assert_eq!(state.step, 1);
    state.step = 2;
    assert!(
        crate::intro::internal_pointer(
            [50., 99.],
            [1280, 720],
            crate::render_settings::FrameLayout::Pillarbox
        )
        .is_none()
    );
    let row = state
        .context
        .catalog
        .row(state.business.unwrap() as usize)
        .unwrap()
        .to_vec();
    let capacity_rate = f32::from_bits(word(&row, 0x58));
    state
        .project_grid(
            camera,
            block.center,
            [1280., 960.],
            crate::render_settings::FrameLayout::Stretch,
            [1280, 960],
        )
        .unwrap();
    let centers = build_panel::cell_centers(state.grid.as_ref().unwrap());
    let occupied = state.context.category_record[0x9c..0xcd]
        .try_into()
        .unwrap();
    // Choose an unoccupied catalog-sized rectangle whose endpoints can be
    // reached outside the panel, so the native drag plate is legal and white.
    let mut chosen = None;
    'placements: for w in 1..=6u32 {
        for h in 1..=6u32 {
            if w * h < word(&row, 0x38) || w * h > word(&row, 0x3c) || w.max(h) > word(&row, 0x40) {
                continue;
            }
            for x in 0..=7 - w {
                for y in 0..=7 - h {
                    let rectangle = [x as i32, y as i32, (x + w - 1) as i32, (y + h - 1) as i32];
                    if !openmt2001::building_pool::can_place(occupied, rectangle) {
                        continue;
                    }
                    let a = centers[(x * 7 + y) as usize];
                    let b = centers[((x + w - 1) * 7 + y + h - 1) as usize];
                    if !state.parent_hit(a.map(|v| v * 0.5))
                        && !state.parent_hit(b.map(|v| v * 0.5))
                    {
                        chosen = Some((w, h, a, b));
                        break 'placements;
                    }
                }
            }
        }
    }
    let (w, h, a, b) = chosen.unwrap();
    state.pointer(Some(a.map(|v| v as i32)));
    state.mouse(true);
    state.pointer(Some(b.map(|v| v as i32)));
    state.mouse(false);
    assert!(state.take_placement_request());
    assert_eq!(state.step, 2);
    // Controlled design0 keeps this input/quote fixture independent of RNG.
    state.apply_placement_choices([0; 3]);
    assert_eq!(state.step, 3);
    // Text90 remains separate from the transparent mode-3 region102.
    state.pointer(Some([370, 210]));
    assert_eq!(state.tutorial_control_at(), Some(90));
    assert!(!click(&mut state, [370, 210]));
    assert_eq!(state.step, 3);
    state.pointer(Some([200, 210]));
    assert_eq!(state.tutorial_control_at(), Some(102));
    assert!(click(&mut state, [200, 210]));
    assert_eq!(state.step, 2);
    assert_eq!(state.take_tutorial_control(), Some(89));
    assert_eq!(state.plate_cells, PlateCells::default());
    state.pointer(Some(a.map(|v| v as i32)));
    state.mouse(true);
    state.pointer(Some(b.map(|v| v as i32)));
    state.mouse(false);
    assert!(state.take_placement_request());
    state.apply_placement_choices([0; 3]);
    assert_eq!(state.step, 3);
    assert!(state.needs_quote);
    assert!(!state.can_submit());
    let request = state.request().unwrap();
    assert_eq!(request.kind, 0);
    assert_eq!(request.size, [w as i32, h as i32]);
    assert_eq!(request.packed_model, state.styles.qualities[0][0]);
    assert!(
        openmt2001::economy::stock_capacity((w * h) as i32, state.height as u8, capacity_rate) > 0
    );
    state.pointer(Some([196, 156]));
    state.mouse(true);
    state.pointer(Some([196, 355]));
    state.mouse(false);
    assert_eq!(state.quality, 0);
    assert!(click(&mut state, [196, 355]));
    assert_eq!(state.quality, 1);
    assert!(state.needs_quote);
    assert_eq!(
        state.request().unwrap().packed_model,
        state.styles.qualities[1][0]
    );
    // Native generic radio children cue on press and after leaving/re-entering
    // while held; release clears the latch for the next press.
    state.pointer(Some([196, 355]));
    assert!(state.mouse(true));
    assert!(state.pointer_click_cue());
    assert!(!state.pointer_click_cue());
    state.pointer(Some([700, 700]));
    assert!(!state.pointer_click_cue());
    state.pointer(Some([196, 355]));
    assert!(state.pointer_click_cue());
    state.pointer(Some([700, 700]));
    assert!(!state.mouse(false));
    state.pointer(Some([196, 355]));
    assert!(state.mouse(true));
    assert!(state.pointer_click_cue());
    assert!(!state.mouse(false));
    // At the default 960x720 window, one planning-panel unit is 1.5
    // physical pixels. The visible native radio and arrow footprints own
    // their respective hitboxes; crossing between adjacent controls does not.
    let panel_point = |p: [f32; 2]| p.map(|v| v / 1.5);
    assert!(hit(QUALITY[1], panel_point([147., 267.])));
    assert!(!hit(QUALITY[0], panel_point([147., 267.])));
    assert!(hit(
        slider_arrows(FLOOR_SLIDER)[1],
        panel_point([270., 223.])
    ));
    assert!(hit(
        slider_arrows(STYLE_SLIDER)[1],
        panel_point([270., 310.5])
    ));
    let floor = state.height;
    assert!(click(&mut state, [360, 298]));
    assert_eq!(state.height, floor + 1);
    assert!(click(&mut state, [76, 298]));
    assert_eq!(state.height, floor);
    // Original432360 event5 captures and samples before release, including
    // points beyond the track. Event6 clears capture without sampling.
    let min = word(&row, 0x48) as i32;
    let max = word(&row, 0x44) as i32;
    state.pointer(Some([120, 298]));
    assert!(!state.mouse(true));
    assert!(
        !state.pointer_click_cue(),
        "native 43f510 track drag is silent"
    );
    state.pointer(Some([600, 298]));
    assert_eq!(
        state.height, max,
        "captured drag clamps to maximum outside panel"
    );
    state.pointer = Some([60., 149.]);
    assert!(!state.mouse(false));
    assert_eq!(
        state.height, max,
        "release does not resample its new position"
    );
    state.pointer(Some([120, 298]));
    state.mouse(true);
    state.pointer(Some([0, 298]));
    assert_eq!(state.height, min);
    assert!(!state.mouse(false));
    state.height = floor;
    state.changed();
    // The native design range is populated by the selected model preview.
    // Obtain that authoritative count before exercising its arrow controls.
    let design_request = state.request().unwrap();
    let design_quote = inspect(design_request.clone());
    assert!(design_quote.preview.is_some());
    state.quote_request = Some(design_request);
    state.quote = Some(design_quote);
    assert!(click(&mut state, [360, 414]));
    assert_eq!(state.choices[1], 1);
    assert!(click(&mut state, [76, 414]));
    assert_eq!(state.choices[1], 0);
    state.pointer(Some([76, 298]));
    state.mouse(true);
    state.pointer(Some([360, 298]));
    assert!(!state.mouse(false));
    assert_eq!(state.height, floor);
    #[cfg(feature = "capture")]
    if let Ok(prefix) = std::env::var("OPENMT2001_PLANNER_CAPTURE") {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let sidewalk_assets = crate::block_sidewalk_labels::Assets::load(
            &index,
            &archive,
            installer,
            &board.blocks,
            &crate::block_sidewalk_labels::load_style(&image, installer).unwrap(),
        )
        .unwrap();
        let selection_assets = crate::selection::Assets::load(
            &openmt2001::pe::PeImage::parse(&executable).unwrap(),
            &index,
            &archive,
        )
        .unwrap();
        let (sidewalk, _) = sidewalk_assets.prepare(&renderer, scene).unwrap();
        for stage in 0..=3 {
            state.step = stage;
            if stage == 1 {
                state.pointer(Some(business_row_points().next().unwrap()));
            }
            state.dirty = true;
            assets.prepare(&renderer, &mut state).unwrap();
            crate::capture_test::capture(
                &renderer,
                state.prepared.as_ref(),
                scene,
                &format!("{prefix}-{stage}.png"),
            );
            if stage == 2 {
                state.pointer(Some(a.map(|v| v as i32)));
                assert!(!state.mouse(true));
                state.pointer(Some(b.map(|v| v as i32)));
                assets.prepare(&renderer, &mut state).unwrap();
                let plate = state.grid_overlay(&renderer).unwrap().unwrap();
                crate::capture_test::capture_scene_world_overlays(
                    &renderer,
                    scene,
                    &[&sidewalk],
                    &[&plate, state.prepared.as_ref().unwrap()],
                    &format!("{prefix}-{stage}-grid.png"),
                );
                assert!(!state.mouse(false));
                assert!(state.take_placement_request());
                state.apply_placement_choices(placement());
            }
        }
        let furniture = state
            .display_rows
            .iter()
            .position(|row| *row == BusinessRow::Business(39))
            .unwrap();
        state.scroll = furniture.saturating_sub(4);
        state.step = 1;
        let furniture_point = [
            200,
            ((BUSINESS_ROW_TOP
                + (furniture - state.scroll) as f32 * BUSINESS_ROW_HEIGHT
                + BUSINESS_ROW_HEIGHT * 0.5)
                * 2.) as i32,
        ];
        state.pointer(Some(furniture_point));
        assert_eq!(state.hovered_business(), Some(39));
        state.pointer(Some([
            200,
            ((BUSINESS_ROW_TOP
                + (BUSINESS_ROWS - 1) as f32 * BUSINESS_ROW_HEIGHT
                + BUSINESS_ROW_HEIGHT * 0.5)
                * 2.) as i32,
        ]));
        assert_eq!(
            state.hovered_business(),
            state
                .display_rows
                .get(state.scroll + BUSINESS_ROWS - 1)
                .and_then(|row| row.business())
        );
        state.pointer(Some([
            200,
            ((BUSINESS_ROW_TOP + BUSINESS_ROWS as f32 * BUSINESS_ROW_HEIGHT) * 2.) as i32,
        ]));
        assert_eq!(state.hovered_business(), None);
        state.pointer(Some(furniture_point));
        state.pointer(Some([700, 700]));
        assert_eq!(state.hovered_business(), None);
        assert_eq!(state.preview_business, Some(39));
        assets.prepare(&renderer, &mut state).unwrap();
        crate::capture_test::capture(
            &renderer,
            state.prepared.as_ref(),
            scene,
            &format!("{prefix}-1-furniture.png"),
        );
        let request = state.request().unwrap();
        let quote = inspect(request.clone());
        assert!(
            quote.preview.is_some(),
            "real planning quote has a model preview"
        );
        let quoted_building = quote.preview.as_ref().unwrap();
        let [lot_x, lot_y, lot_w, lot_d] = quoted_building.spec.lot;
        let occupied: &[u8; 49] = state.context.category_record[0x9c..0xcd]
            .try_into()
            .unwrap();
        assert!(
            openmt2001::building_pool::can_place(
                occupied,
                [
                    i32::from(lot_x),
                    i32::from(lot_y),
                    i32::from(lot_x + lot_w - 1),
                    i32::from(lot_y + lot_d - 1),
                ]
            ),
            "the quoted footprint is unoccupied in the native 7x7 grid"
        );
        for existing in scene
            .inspection_buildings
            .iter()
            .filter(|b| b.category == state.context.category)
        {
            let [x, y, w, d] = existing.lot;
            assert!(
                lot_x + lot_w <= x || x + w <= lot_x || lot_y + lot_d <= y || y + d <= lot_y,
                "quoted footprint intersects existing logical building lot"
            );
        }
        let block = board
            .blocks
            .iter()
            .find(|block| block.id == state.context.category)
            .unwrap();
        assert_eq!(
            quoted_building.center,
            [
                block.center[0] - 35. + f32::from(lot_x) * 10. + f32::from(lot_w) * 5.,
                block.center[1] - 35. + f32::from(lot_y) * 10. + f32::from(lot_d) * 5.,
            ],
            "quoted preview retains native lot-center placement"
        );
        state.quote_request = Some(request);
        state.quote = Some(quote);
        state.reset_preview();
        state.needs_quote = false;
        state.step = 3;
        state.dirty = true;
        assets.prepare(&renderer, &mut state).unwrap();
        let build_file = read("OPENMT2001_BUILD_FILE");
        let suncols = read("OPENMT2001_SUNCOLS");
        state
            .preview(
                &renderer,
                scene.camera,
                scene.fog,
                &selection_assets,
                PreviewFiles {
                    build_file: &build_file,
                    executable: &executable,
                    directory: &directory,
                    archive: &archive,
                    suncols: &suncols,
                    phase: 9,
                },
            )
            .unwrap()
            .unwrap();
        assert_eq!(
            state.preview_failure(),
            None,
            "original preview materials must resolve"
        );
        assert!(state.grid_overlay(&renderer).unwrap().is_none());
        let preview = state.preview_cache.as_ref().unwrap();
        let marker = state.preview_marker().expect("quoted building marker");
        crate::capture_test::capture_scene_overlays(
            &renderer,
            scene,
            &[&sidewalk, preview, marker, state.prepared.as_ref().unwrap()],
            &format!("{prefix}-3-quoted.png"),
        );
        crate::capture_test::capture_scene_world_overlays(
            &renderer,
            scene,
            &[&sidewalk, preview, marker],
            &[state.prepared.as_ref().unwrap()],
            &format!("{prefix}-3-quoted-depth.png"),
        );
        let retained = state.preview_cache.as_ref().unwrap() as *const PreparedScene;
        let retained_marker = state.preview_marker().unwrap() as *const PreparedScene;
        state
            .preview(
                &renderer,
                scene.camera,
                scene.fog,
                &selection_assets,
                PreviewFiles {
                    build_file: &build_file,
                    executable: &executable,
                    directory: &directory,
                    archive: &archive,
                    suncols: &suncols,
                    phase: 9,
                },
            )
            .unwrap();
        assert_eq!(
            retained,
            state.preview_cache.as_ref().unwrap() as *const PreparedScene
        );
        assert_eq!(
            retained_marker,
            state.preview_marker().unwrap() as *const PreparedScene
        );
    }
    state.step = 3;
    click(&mut state, [300, 550]);
    assert!(state.close);
}

#[cfg(test)]
mod caption_tests {
    #[test]
    fn planner_caption_and_value_color_indices() {
        for (class, ids) in [
            ("stage headings", &[1512, 1522, 1514, 1515][..]),
            ("Provides heading", &[1513][..]),
            ("adjustment captions", &[1516, 1520, 1518][..]),
            ("cost captions", &[1521, 1523][..]),
        ] {
            for &id in ids {
                assert_eq!(super::planner_text_color_index(id), 16, "{class}: {id}");
            }
        }
        assert_eq!(
            super::PROVIDES_TEXT_COLOR_INDEX,
            9,
            "provided goods/services"
        );
        for (class, ids) in [
            ("selected types", &[860, 859, 861][..]),
            ("floor and style counts", &[1519][..]),
            ("quality choices", &[1656, 1655, 1657][..]),
            ("amounts and capacity", &[2243, 2244, 1524, 1525][..]),
        ] {
            for &id in ids {
                assert_eq!(super::planner_text_color_index(id), 0, "{class}: {id}");
            }
        }
    }

    #[test]
    #[ignore = "requires original v1.4 static planner caption glyph fixture"]
    fn original_static_adjustment_caption_glyphs() {
        assert_native_fixture(
            "NATIVE_CONSTRUCTION_STATIC_LABELS",
            b"MTCLBL01",
            &[1516, 1520, 1518],
            3,
            0,
        );
    }
    #[test]
    #[ignore = "requires original v1.4 quality-label glyph fixture"]
    fn original_quality_label_glyphs() {
        assert_native_fixture(
            "NATIVE_CONSTRUCTION_QUALITY_LABELS",
            b"MTQLBL01",
            &[1656, 1655, 1657],
            0,
            3,
        );
    }
    #[test]
    #[ignore = "requires original v1.4 stage-title glyph fixture"]
    fn original_stage_title_glyphs() {
        assert_native_fixture(
            "NATIVE_CONSTRUCTION_STAGE_TITLE",
            b"MTSTTL01",
            &[1512, 1521],
            3,
            4,
        );
    }
    #[test]
    #[ignore = "requires original v1.4 numeric-caption glyph fixture"]
    fn original_floor_count_glyphs() {
        assert_native_fixture(
            "NATIVE_CONSTRUCTION_FLOOR_COUNT",
            b"MTFCNT01",
            &[1519],
            3,
            5,
        );
    }
    #[test]
    #[ignore = "requires original v1.4 short and wrapped block-title fixture"]
    fn original_block_title_glyphs() {
        assert_native_fixture(
            "NATIVE_CONSTRUCTION_BLOCK_TITLE",
            b"MTBTIT01",
            &[1436, 1437, 1438],
            1,
            4,
        );
    }
    fn assert_native_fixture(path: &str, magic: &[u8; 8], ids: &[u32], font_id: u32, style: u32) {
        let data = std::fs::read(openmt2001::fixtures::path(path)).unwrap();
        assert_eq!(&data[..8], magic);
        let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
        assert_eq!(word(8), 0x037f);
        let font_length = word(12) as usize;
        assert_eq!(word(16) as usize, ids.len());
        let font = &data[20..20 + font_length];
        let mut at = 20 + font_length;
        for &expected_id in ids {
            let id = word(at);
            assert_eq!(id, expected_id);
            assert_eq!(word(at + 4), font_id, "original constructor font");
            let bounds = std::array::from_fn(|i| f32::from_bits(word(at + 8 + i * 4)));
            let text_length = word(at + 24) as usize;
            at += 28;
            let encoded = &data[at..at + text_length];
            at += text_length;
            let mut pages = [super::Surface::solid(), super::Surface::solid()];
            match style {
                0 => crate::ui::text_widget_style0(&mut pages, font, encoded, bounds, 0xffffffff),
                3 => crate::ui::text_widget_style3(&mut pages, font, encoded, bounds, 0xffffffff),
                4 => crate::ui::text_widget_style4(&mut pages, font, encoded, bounds, 0xffffffff),
                5 => crate::ui::text_widget_style5(&mut pages, font, encoded, bounds, 0xffffffff),
                _ => unreachable!(),
            }
            .unwrap();
            for (page, actual) in pages.iter().enumerate() {
                let count = word(at) as usize;
                at += 4;
                assert_eq!(
                    actual.vertices.len(),
                    count * 6,
                    "label {id} page {page} glyph count"
                );
                for glyph in 0..count {
                    for (vertex, index) in [0, 1, 2, 5].into_iter().enumerate() {
                        let actual_vertex = actual.vertices[glyph * 6 + index];
                        for (axis, value) in actual_vertex[..3].iter().enumerate() {
                            assert_eq!(
                                value.to_bits(),
                                word(at + glyph * 48 + vertex * 12 + axis * 4),
                                "label {id} page {page} glyph {glyph} position {vertex}:{axis}"
                            );
                        }
                    }
                }
                at += count * 48;
                for glyph in 0..count {
                    for (vertex, index) in [0, 1, 2, 5].into_iter().enumerate() {
                        let actual_vertex = actual.vertices[glyph * 6 + index];
                        for axis in 0..2 {
                            assert_eq!(
                                actual_vertex[6 + axis].to_bits(),
                                word(at + glyph * 32 + vertex * 8 + axis * 4),
                                "label {id} page {page} glyph {glyph} UV {vertex}:{axis}"
                            );
                        }
                    }
                }
                at += count * 32;
            }
        }
        assert_eq!(at, data.len());
    }
}

mod slider_tests {
    #[test]
    #[ignore = "requires original construction list/slider fixture"]
    fn construction_list_and_slider_background_match_original() {
        let source = openmt2001::fixtures::path("NATIVE_BUILDER_SLIDERS");
        let font = std::fs::read(source.with_file_name("native-construction-font.bin")).unwrap();
        assert_eq!(&font[..8], b"MTCFONT1");
        let fw = |at| u32::from_le_bytes(font[at..at + 4].try_into().unwrap());
        assert_eq!(fw(8), 0x037f);
        // This isolated font/list probe used gap0 (its font header records
        // the 9px glyph height). The live planner sets gap2 at 42311b/423124.
        let probe_pitch = fw(12) as f32;
        let planner_gap = 2.;
        assert_eq!(super::BUSINESS_ROW_HEIGHT, probe_pitch + planner_gap);
        assert_eq!(super::BUSINESS_ROW_TOP, fw(20) as f32);
        let list = std::fs::read(source.with_file_name("native-construction-list.bin")).unwrap();
        assert_eq!(&list[..8], b"MTCLIST1");
        let word = |at| u32::from_le_bytes(list[at..at + 4].try_into().unwrap());
        assert_eq!(word(8), 0x037f);
        assert_eq!(word(12), 13);
        let rect = |at| std::array::from_fn::<_, 4, _>(|i| f32::from_bits(word(at + i * 4)));
        for (actual, expected) in [
            (super::BUSINESS_LIST, rect(16)),
            (
                crate::ui::slider_track(super::BUSINESS_SCROLL, true),
                rect(32),
            ),
            (super::BUSINESS_UP, rect(48)),
            (super::BUSINESS_DOWN, rect(64)),
        ] {
            for (a, b) in actual.into_iter().zip(expected) {
                assert!((a - b).abs() < 0.0001);
            }
        }
        for i in 0..word(80) as usize {
            let y = word(84 + i * 8) as f32;
            if (super::BUSINESS_LIST[1]..=super::BUSINESS_LIST[3]).contains(&y) {
                let row = word(88 + i * 8) as usize;
                let inset = super::BUSINESS_LIST[1] + 3.;
                let planner_y = if y < inset {
                    y
                } else {
                    inset + (y - inset) * super::BUSINESS_ROW_HEIGHT / probe_pitch
                };
                assert_eq!(
                    super::business_row([50., planner_y]),
                    (row < super::BUSINESS_ROWS).then_some(row)
                );
            }
        }
        let mut at = 84 + word(80) as usize * 8;
        let count = word(at);
        at += 4;
        for _ in 0..count {
            let row = word(at) as usize;
            let fills = word(at + 8) as usize;
            at += 12;
            assert_eq!(
                fills, 2,
                "original hover fill precedes opaque selected fill"
            );
            for i in 0..fills {
                let mut expected = rect(at);
                expected[1] += row as f32 * planner_gap;
                expected[3] += (row + 1) as f32 * planner_gap;
                let (actual, color) = super::business_selection(row);
                for (a, b) in actual.into_iter().zip(expected) {
                    assert!((a - b).abs() < 0.0001);
                }
                assert_eq!(word(at + 16), if i == 0 { 0xff6ed1e1 } else { color });
                at += 20;
            }
        }
        assert_eq!(at, list.len());
        let data = std::fs::read(source.with_file_name("native-slider-track.bin")).unwrap();
        assert_eq!(&data[..8], b"MTTRACK1");
        let w = |at| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
        assert_eq!(w(8), 0x037f);
        for i in 0..w(12) as usize {
            let at = 16 + i * 48;
            let track = std::array::from_fn(|j| f32::from_bits(w(at + 12 + j * 4)));
            let expected = std::array::from_fn(|j| f32::from_bits(w(at + 28 + j * 4)));
            assert_eq!(
                crate::ui::slider_background(track, w(at) != 0, w(at + 4) > 0 && w(at + 8) == 0),
                (expected, w(at + 44))
            );
        }
    }
    #[test]
    #[ignore = "requires original slider constructor/input fixture"]
    fn matches_native_builder_slider_geometry_and_input() {
        let bytes = std::fs::read(openmt2001::fixtures::path("NATIVE_BUILDER_SLIDERS")).unwrap();
        assert_eq!(&bytes[..8], b"MTSLDR01");
        let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!(word(8), 0x037f);
        let constructors = word(12) as usize;
        let mut at = 16;
        for _ in 0..constructors {
            let x = word(at + 4) as i32 as f32;
            let y = word(at + 8) as i32 as f32;
            let width = word(at + 12) as i32 as f32;
            let bounds = [x, y, x + width, y + 16.];
            let native = |offset| {
                std::array::from_fn::<_, 4, _>(|i| f32::from_bits(word(at + 20 + offset + i * 4)))
            };
            assert_eq!(super::slider_track(bounds), native(16));
            assert_eq!(super::slider_arrows(bounds), [native(36), native(52)]);
            at += 88;
        }
        let draws = word(at) as usize;
        at += 4;
        for _ in 0..draws {
            let maximum = word(at) as i32;
            let value = word(at + 4) as i32;
            let disabled = word(at + 8) != 0;
            let handle = super::slider_handle([116., 75.5, 284., 90.5], value, maximum);
            for (i, value) in handle.iter().enumerate() {
                assert_eq!(value.to_bits(), word(at + 12 + i * 4));
            }
            let fill = if disabled || maximum == 0 {
                0xcc676767
            } else {
                0xff1067cf
            };
            for i in 0..4 {
                assert_eq!(fill, word(at + 28 + i * 4));
            }
            let colors = if disabled || maximum == 0 {
                [0xb4505050, 0xb4909090]
            } else {
                [0xff90c0e0, 0xff104790]
            };
            for (strip, points) in super::slider_edges(handle).iter().enumerate() {
                for (i, point) in points.iter().enumerate() {
                    let base = at + 44 + strip * 64 + i * 16;
                    assert_eq!(point[0].to_bits(), word(base));
                    assert_eq!(point[1].to_bits(), word(base + 4));
                    assert_eq!(0.5f32.to_bits(), word(base + 8));
                    assert_eq!(colors[strip], word(base + 12));
                }
            }
            at += 172;
        }
        let count = word(at) as usize;
        at += 4;
        for row in bytes[at..].as_chunks::<12>().0 {
            let w = |offset| u32::from_le_bytes(row[offset..offset + 4].try_into().unwrap());
            assert_eq!(
                super::slider_selection([116., 75.5, 284., 90.5], w(4) as f32, w(0) as i32),
                w(8) as i32
            );
        }
        assert_eq!(bytes.len(), at + count * 12);
        let path = openmt2001::fixtures::path("NATIVE_BUILDER_SLIDERS")
            .with_file_name("native-builder-slider-arrows.bin");
        let arrows = std::fs::read(path).unwrap();
        assert_eq!(&arrows[..8], b"MTSLARR1");
        for row in arrows[16..].as_chunks::<24>().0 {
            let w = |offset| u32::from_le_bytes(row[offset..offset + 4].try_into().unwrap());
            for (i, (pressed, hovered, enabled)) in [
                (false, false, true),
                (false, true, true),
                (true, true, true),
                (false, false, false),
                (true, false, true),
            ]
            .into_iter()
            .enumerate()
            {
                assert_eq!(
                    super::slider_arrow_texture(w(0) as usize, pressed, hovered, enabled),
                    w(4 + i * 4) as usize
                );
            }
        }
    }
}

#[cfg(test)]
mod mesh_facing_tests {
    use super::*;
    use openmt2001::{mesh::CachedMesh, pe::PeImage, ui_mesh};

    // Test oracle only: production uses a finite authored part list, not a
    // new renderer/filter. Raw mesh Y is negated by the shared panel loader.
    fn area(positions: &[[f32; 3]], ids: [usize; 3]) -> f64 {
        let [a, b, c] = ids.map(|id| [f64::from(positions[id][0]), -f64::from(positions[id][1])]);
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    }
    #[test]
    fn canonical_facing_oracle_checks_orientation_degeneracy_and_order() {
        let positions = [
            [0., 0., 9.],
            [0., -2., 9.],
            [3., -2., 9.],
            [3., 0., 9.],
            [1.5, -1., 9.],
        ];
        let triangles = [[0, 2, 1], [0, 1, 2], [0, 4, 2], [0, 0, 1], [0, 2, 3]];
        assert_eq!(
            triangles.map(|ids| area(&positions, ids)),
            [6., -6., 0., 0., -6.]
        );
        let fronts = |points: &[[f32; 3]]| {
            triangles
                .into_iter()
                .filter(|&ids| area(points, ids) < 0.)
                .collect::<Vec<_>>()
        };
        assert_eq!(fronts(&positions), [[0, 1, 2], [0, 2, 3]]);
        assert_eq!(fronts(&positions.map(|[x, y, z]| [x, -y, z])), [[0, 2, 1]]);
        assert_eq!(
            fronts(&positions.map(|[x, y, _]| [x * 2. + 11., y * 3. - 7., -99.])),
            [[0, 1, 2], [0, 2, 3]]
        );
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
    fn same_surface(a: &Surface, b: &Surface) {
        assert_eq!(a.vertices, b.vertices);
        assert_eq!(a.alpha, b.alpha);
        assert_eq!((a.width, a.height), (b.width, b.height));
        assert_eq!(a.pixels, b.pixels);
        assert!(matches!(
            a.draw().mode,
            openmt2001::render::SurfaceMode::Overlay
        ));
    }
    fn supplied() -> Assets {
        let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        guard(
            &directory,
            "8ecb0d18a3896eba61db9ff6edc10869a84a64229169b52f0f7d981b81980d52",
        );
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let payload = |name: &str| {
            let e = index.find(name).unwrap();
            &archive[e.offset as usize..(e.offset + e.length) as usize]
        };
        let name = "gamedata2/brand_new_panels/main_panel_v2.tm";
        guard(
            payload(name),
            "b405f1b5146fdc6ea76a13984a7cd97f54c13ce41cb26f752c4ffec62549eab1",
        );
        for (name, hash) in [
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
            guard(payload(name), hash);
        }
        let executable = read("OPENMT2001_EXE");
        guard(
            &executable,
            "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        );
        let parameter = openmt2001::fixtures::path("PARAMETERS");
        let installer = parameter.parent().unwrap().parent().unwrap();
        guard(
            &fs::read(installer.join("Standard/fonts/tahoma12bldnoantip.tab")).unwrap(),
            "03b9924e83bb7a8c650bd58c87bcb3d669dcdf0198bb240e5f964d434d8c62be",
        );
        guard(
            &fs::read(installer.join("Standard/fonts/tahoma10bldnoantip.tab")).unwrap(),
            "7df258462744a70bce18516dd6d79239cd0fd434c7e100ce4ef8ad399d36c644",
        );
        guard(
            &fs::read(installer.join("Standard/fonts/cust640p.tab")).unwrap(),
            "082d6a0488289a0926ee3b2e279882a03c31922e6f1ec6aa75e56a6ffc1d72d5",
        );
        guard(
            &fs::read(installer.join("parameters/1930.prm")).unwrap(),
            "1c172a6fb41104ae39ca24b7a171e93d3619c8b8dc642b4b6dfddacca32e1648",
        );
        guard(
            &fs::read(installer.join("parameters/1940.prm")).unwrap(),
            "adfe73d6999158310ca5988a05a097263e383f30bb753d3c2fc3b76e5815e142",
        );
        guard(
            &fs::read(installer.join("parameters/1950.prm")).unwrap(),
            "70ec82d8074a2f0ba853fc450e911fef7a14025262876d71f5818de3a215a526",
        );
        guard(
            &fs::read(installer.join("parameters/1960.prm")).unwrap(),
            "98cc9a74d43e0a39b95141d5b7bfe80493dacc58d5f3a651df9f2c97a274477a",
        );
        guard(
            &fs::read(installer.join("parameters/1970.prm")).unwrap(),
            "98cc9a74d43e0a39b95141d5b7bfe80493dacc58d5f3a651df9f2c97a274477a",
        );
        guard(
            &fs::read(installer.join("parameters/1980.prm")).unwrap(),
            "98cc9a74d43e0a39b95141d5b7bfe80493dacc58d5f3a651df9f2c97a274477a",
        );
        guard(
            &fs::read(installer.join("parameters/1990.prm")).unwrap(),
            "98cc9a74d43e0a39b95141d5b7bfe80493dacc58d5f3a651df9f2c97a274477a",
        );
        guard(
            &fs::read(installer.join("parameters/2000.prm")).unwrap(),
            "98cc9a74d43e0a39b95141d5b7bfe80493dacc58d5f3a651df9f2c97a274477a",
        );
        // Assets::load stores these strings without indexing them; no planner
        // State/Context or worker is opened by this geometry/material fixture.
        let assets = Assets::load(&index, &archive, installer, &[], &executable).unwrap();
        let mesh = CachedMesh::parse(payload(name)).unwrap();
        assert_eq!(
            (mesh.vertex_count, mesh.parts.len(), mesh.frames),
            (196, 49, 10)
        );
        let pos = mesh.positions(9).unwrap();
        let uv = mesh.uvs();
        let regions = ui_mesh::regions(&mesh, 9).unwrap();
        assert_eq!(regions.len(), 49);
        assert_eq!(
            regions.iter().map(|r| r.part).collect::<Vec<_>>(),
            (0..49).collect::<Vec<_>>()
        );
        // The shared helper must return every region even when most parts
        // are not uploaded. Verify raw indexed bounds for all 49 records.
        let (shared, bounds) =
            ui::panel_frame_base(&index, &archive, name, &(0..9).collect::<Vec<_>>(), 9).unwrap();
        assert_eq!(bounds.len(), 49);
        for (i, region) in regions.iter().enumerate() {
            let ids = mesh.parts[region.part].vertex_indices().collect::<Vec<_>>();
            let expected = [
                ids.iter().map(|&j| pos[j][0]).fold(f32::INFINITY, f32::min),
                ids.iter()
                    .map(|&j| -pos[j][1])
                    .fold(f32::INFINITY, f32::min),
                ids.iter()
                    .map(|&j| pos[j][0])
                    .fold(f32::NEG_INFINITY, f32::max),
                ids.iter()
                    .map(|&j| -pos[j][1])
                    .fold(f32::NEG_INFINITY, f32::max),
            ];
            assert_eq!(region.bounds, expected);
            assert_eq!(bounds[i], expected);
        }
        assert_eq!(assets.entry_bounds, regions[16].bounds);
        assert_eq!(
            assets.input_bounds,
            ui_mesh::parent_bounds(&mesh, 9).unwrap()
        );
        for (i, name) in [
            (9, "P_MAIN_MAIN_WINDOW"),
            (10, "P_MAIN_VERTCAL_BAR_BACKING"),
            (11, "P_MAIN_TITLE_AREA_BACKING"),
        ] {
            assert_eq!(regions[i].name, name);
        }
        assert_eq!(
            assets.base.len(),
            10,
            "nine borders and the live palette, no black placeholders"
        );
        let mut counts = [0usize; 2];
        for (part_id, part) in mesh.parts[..12].iter().enumerate() {
            let ids = part.vertex_indices().collect::<Vec<_>>();
            for triangle in ids.as_chunks::<3>().0 {
                let signed = area(&pos, *triangle);
                assert!(signed.is_finite() && signed != 0.);
                if part_id < 9 {
                    assert!(signed < 0.);
                    counts[0] += 1;
                } else {
                    assert!(signed > 0.);
                    counts[1] += 1;
                }
            }
            let textures =
                TextureSet::parse(payload(mesh.texture_names[part.texture as usize])).unwrap();
            if part_id < 9 {
                // #712: this material comes from the archive cache-hit path.
                let mut expected = Surface::from_cached_texture(&textures.textures[0]);
                for id in ids {
                    expected.vertices.push([
                        pos[id][0],
                        -pos[id][1],
                        0.5,
                        1.,
                        1.,
                        1.,
                        uv[id][0],
                        uv[id][1],
                    ]);
                    expected.alpha.push(255);
                }
                same_surface(&assets.base[part_id], &expected);
                same_surface(&assets.base[part_id], &shared[part_id]);
            } else {
                assert!(
                    textures.textures[0]
                        .texels
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .all(|&p| p == [0, 0, 0, 137])
                );
            }
        }
        assert_eq!(counts, [18, 6]);
        let image = PeImage::parse(&executable).unwrap();
        // 423409..423459 replaces the shared grey title with a block-colour
        // gradient. The base leaves it transparent; paint_title draws it.
        let palette = ui::mpp_background_title(&mesh, 9, &image, Some([0; 4])).unwrap();
        same_surface(&assets.base[9], &palette);
        assert!(!palette.vertices.is_empty());
        assets
    }
    #[test]
    #[ignore = "requires SHA-pinned original Build mesh/materials/PE/fonts/year parameters; CPU only"]
    fn supplied_build_front_parts_regions_and_materials() {
        let _ = supplied();
    }

    #[cfg(feature = "capture")]
    #[test]
    #[ignore = "SHA-pinned supplied assets, offscreen GPU and output path; base/palette diagnostic only"]
    fn capture_build_base_palette_over_checker() {
        let assets = supplied();
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let mut checker = Surface::solid();
        for row in 0..15 {
            for col in 0..20 {
                let color = if (row + col) % 2 == 0 {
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
                    [color; 4],
                );
            }
        }
        let underlay = renderer
            .prepare(&[checker.draw()], PROJECTION, None)
            .unwrap();
        let panel = renderer
            .prepare(
                &assets.base.iter().map(Surface::draw).collect::<Vec<_>>(),
                PROJECTION,
                None,
            )
            .unwrap();
        crate::capture_test::capture_overlay(
            &renderer,
            &underlay,
            &panel,
            &std::env::var("OPENMT2001_BUILD_BASE_CAPTURE_PATH").unwrap(),
        );
    }
}

#[cfg(test)]
mod plate_size_label_tests {
    #[test]
    fn plate_size_uses_the_original_lower_case_x_format() {
        assert_eq!(super::plate_size_label([4, 7, 6, 9]), "3 x 3");
        assert_eq!(super::plate_size_label([0, 0, 0, 1]), "1 x 2");
    }
}

#[cfg(test)]
mod plate_readout_tests {
    use super::*;

    const BAKERY: u32 = 7;

    /// A planner at step 3 for a business limited to a 2 x 2 plate (area
    /// 4..=4, longest side 2), over an empty lot projected as a regular
    /// 40-unit grid well clear of the panel.
    fn planner() -> State {
        let mut rows = [[0u8; openmt2001::business_pool::BUSINESS_INFO_SIZE];
            openmt2001::business_pool::BUSINESS_INFO_COUNT];
        let row = &mut rows[BAKERY as usize];
        for (offset, value) in [(0x38, 4u32), (0x3c, 4), (0x40, 2), (0x48, 1)] {
            row[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        let context = Context {
            category: 0,
            category_record: [0; 0x17c],
            catalog: openmt2001::business_pool::BusinessCatalog::from_rows(rows),
            products: [[[0; 2]; 6]; 45],
            commodities: [[0; 0x1c]; 32],
            current_owner: 0,
            player_active: true,
            category_owners: [0; 52],
            players: Vec::new(),
            era: 0,
        };
        State {
            input_bounds: [0., 0., 10., 10.],
            context,
            styles: Styles::default(),
            businesses: vec![BAKERY],
            display_rows: Vec::new(),
            type_businesses: [vec![BAKERY], Vec::new(), Vec::new()],
            kind: 1,
            tutorial_build_type: -1,
            tutorial_build_use: 999,
            tutorial_activated: None,
            model_variants: 0,
            model_query_key: None,
            step: 2,
            business: Some(BAKERY),
            preview_business: Some(BAKERY),
            rectangle: None,
            height: 1,
            quality: 0,
            choices: [0; 3],
            scroll: 0,
            pointer: None,
            pressed: None,
            button_down: false,
            list_selected: false,
            scroll_repeat: Default::default(),
            click_latch: None,
            slider_capture: None,
            drag: None,
            plate_cells: PlateCells::default(),
            held_plate: None,
            plate_alpha: 0x80,
            plate_delta: 0x20,
            grid: Some(std::array::from_fn(|i| {
                [100. + 40. * (i / 8) as f32, 100. + 40. * (i % 8) as f32]
            })),
            activity: Default::default(),
            quote: None,
            preview_cache: None,
            preview_marker_cache: None,
            preview_draws: 0,
            preview_failure: None,
            preview_phase: None,
            release_preview: None,
            pending: None,
            placement_choices_pending: false,
            placement_pending: None,
            quote_request: None,
            needs_quote: false,
            submit: false,
            close: false,
            restore_property_mode: false,
            message: None,
            dirty: true,
            prepared: None,
        }
    }

    #[test]
    fn planner_grid_matches_world_pixels_in_each_layout() {
        use crate::render_settings::{FrameLayout, RenderScale};
        use openmt2001::{camera as cpu, picking};
        let camera = openmt2001::flyby::CameraSample {
            eye: [150., 140., 180.],
            target: [25., 0., 0.],
            up: [0., 1., 0.],
            vertical_fov: openmt2001::gameplay_values::camera::CITY_VERTICAL_FOV,
        };
        let center = [40., 50.];
        let view = cpu::translated_scene_view(
            cpu::scene_view_with_up(camera.eye, camera.target, camera.up),
            [center[0], 0., center[1]],
        );
        let bounds = picking::category_bounds([])
            .unwrap()
            .map(|p| cpu::transform_scene_point(view, p));
        let points = build_panel::grid_points(&bounds).unwrap();
        let [near, far] = cpu::city_clip(camera.eye[1]).unwrap();
        for window in [[3024, 1964], [3840, 2160], [900, 1200]] {
            for layout in [
                FrameLayout::Aspect,
                FrameLayout::Widescreen,
                FrameLayout::Stretch,
                FrameLayout::Pillarbox,
            ] {
                for scale in [RenderScale::Fixed, RenderScale::Native] {
                    let target = crate::frame_target::physical_size(scale, layout, window, 8192);
                    let world = crate::frame_target::world_logical_size(window, layout);
                    let projection = picking::QueryProjection::new(
                        world[0],
                        world[1],
                        camera.vertical_fov,
                        near,
                        far,
                    )
                    .unwrap();
                    let [x, y, w, h] = if layout.preserves_ui_aspect_over_world() {
                        openmt2001::render::aspect_ui_viewport(target[0], target[1])
                    } else {
                        [0, 0, target[0], target[1]]
                    }
                    .map(|v| v as f32);
                    let mut state = planner();
                    state
                        .project_grid(camera, center, world, layout, target)
                        .unwrap();
                    for (grid, point) in state.grid.unwrap().iter().zip(points) {
                        let projected = projection.project_coordinates(point);
                        let overlay = [x + grid[0] * w / 1280., y + grid[1] * h / 960.];
                        let expected = [
                            projected[0] * target[0] as f32 / world[0],
                            projected[1] * target[1] as f32 / world[1],
                        ];
                        for axis in 0..2 {
                            assert!(
                                (overlay[axis] - expected[axis]).abs() < 0.002,
                                "{window:?} {layout:?} {scale:?}: {overlay:?} != {expected:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn explicit_planner_cancel_requests_ordinary_property_mode_only_on_activation() {
        let [l, t, r, b] = CANCEL;
        for release_inside in [false, true] {
            let mut state = planner();
            state.pointer(Some([(l + r) as i32, (t + b) as i32]));
            state.mouse(true);
            state.service_held();
            if !release_inside {
                state.pointer(Some([700, 700]));
            }
            state.mouse(false);
            assert_eq!(state.close, release_inside);
            assert_eq!(state.restore_property_mode, release_inside);
        }
    }

    #[test]
    fn catalogue_arrows_press_repeat_release_and_cancel() {
        for (bounds, delta) in [(BUSINESS_UP, -1isize), (BUSINESS_DOWN, 1)] {
            let mut state = planner();
            state.step = 1;
            state.display_rows = (0..30).map(BusinessRow::Business).collect();
            state.scroll = 10;
            let p = [
                ((bounds[0] + bounds[2]) as i32),
                ((bounds[1] + bounds[3]) as i32),
            ];
            state.pointer(Some(p));
            assert!(state.mouse(true));
            assert_eq!(state.scroll, (10 + delta) as usize);
            for _ in 1..=10 {
                state.held_update();
            }
            assert_eq!(state.scroll, (10 + delta) as usize);
            state.held_update();
            state.held_update();
            assert_eq!(state.scroll, (10 + 3 * delta) as usize);
            state.pointer(None);
            for _ in 0..20 {
                state.held_update();
            }
            assert_eq!(state.scroll, (10 + 3 * delta) as usize);
            state.pointer(Some(p));
            state.held_update();
            assert_eq!(state.scroll, (10 + 4 * delta) as usize);
            assert!(!state.mouse(false));
            state.held_update();
            assert_eq!(state.scroll, (10 + 4 * delta) as usize);
            for cancel in [false, true] {
                state.pointer(Some(p));
                state.mouse(true);
                let scroll = state.scroll;
                if cancel {
                    state.cancel_press();
                } else {
                    state.pointer(None);
                }
                for _ in 0..20 {
                    state.held_update();
                }
                assert_eq!(state.scroll, scroll);
                state.mouse(false);
            }
        }
    }

    #[test]
    fn planner_activity_closes_on_busy_or_nonhuman_tick_without_input() {
        for (busy, active) in [(1, true), (0, false)] {
            let mut state = planner();
            state.activity(true).unwrap();
            let mut context = state.context.clone();
            context.category_record[0x6c] = busy;
            context.player_active = active;
            state.activity.lock().unwrap().refresh = Some(Ok(build_panel::ActivityRefresh {
                context,
                request: None,
                quote: None,
            }));
            assert!(!state.close, "world mutation alone is not a UI tick");
            state.activity(false).unwrap();
            assert!(!state.close, "a hidden planner does not consume activity");
            state.activity(true).unwrap();
            assert!(state.close);
        }
    }

    #[test]
    fn planner_activity_prices_stay_cached_until_tick_and_reject_stale_form() {
        let mut state = planner();
        state.step = 3;
        state.rectangle = Some([0, 0, 1, 1]);
        state.styles.qualities[0] = vec![0];
        state.quote = Some(BuildInspection {
            total: 100.,
            category_locked: false,
            placement_allowed: true,
            affordable: true,
            preview: None,
            submitted: false,
            command: openmt2001::construction::Command {
                category: 0,
                rectangle: [0, 0, 1, 1],
                height: 1,
                kind: 1,
                business: BAKERY,
                variation: 0,
                quality: 0,
                owner: 1,
                components: [0.; 4],
            },
        });
        state.activity(true).unwrap();
        state.context.category_record[0x84..0x88].copy_from_slice(&200f32.to_le_bytes());
        state.activity(true).unwrap();
        assert_eq!(state.quote.as_ref().unwrap().total, 100.);
        let sample = |context, request| build_panel::ActivityRefresh {
            context,
            request,
            quote: Some(build_panel::ActivityQuote {
                total: 200.,
                affordable: false,
                components: [50.; 4],
            }),
        };
        let request = state.activity.lock().unwrap().request.clone();
        state.activity.lock().unwrap().refresh =
            Some(Ok(sample(state.context.clone(), request.clone())));
        state.activity(true).unwrap();
        let quote = state.quote.as_ref().unwrap();
        assert_eq!(quote.total, 200.);
        assert!(!quote.affordable);
        assert_eq!(quote.command.components, [50.; 4]);
        state.activity.lock().unwrap().refresh = Some(Ok(sample(state.context.clone(), request)));
        state.height = 2;
        state.quote.as_mut().unwrap().total = 300.;
        state.activity(true).unwrap();
        assert_eq!(
            state.quote.as_ref().unwrap().total,
            300.,
            "old form sample was discarded"
        );
    }

    #[test]
    fn planner_activity_updates_context_without_inventing_ownership_exit() {
        let mut state = planner();
        state.activity(true).unwrap();
        let mut context = state.context.clone();
        context.category_record[5] = 2;
        context.category_record[0x9c] = 1;
        context.category_record[0x6c] = 2;
        state.activity.lock().unwrap().refresh = Some(Ok(build_panel::ActivityRefresh {
            context,
            request: None,
            quote: None,
        }));
        state.activity(true).unwrap();
        assert!(!state.close);
        assert_eq!(state.context.category_record[5], 2);
        assert_eq!(state.context.category_record[0x9c], 1);
    }

    // Minimal version-9 model table: larger plates and taller buildings have
    // three templates at Low quality, but two at High quality.
    fn style_models() -> Vec<u8> {
        let mut models = Vec::new();
        for (width, height, quality, count) in
            [(4, 4, 1, 3), (4, 3, 1, 2), (3, 4, 1, 2), (4, 4, 3, 2)]
        {
            for _ in 0..count {
                let mut model = [0u8; 28];
                model[21] = width;
                model[22] = 4;
                model[24] = 1;
                model[25] = quality;
                model[26] = height;
                model[27] = 1;
                models.extend_from_slice(&model);
            }
        }
        let mut bytes = vec![0u8; 100];
        for (index, value) in [
            (0, 0x4c6d4266),
            (1, 9),
            (2, 100 + models.len() as u32),
            (21, models.len() as u32 / 28),
            (22, 100),
        ] {
            bytes[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }
        bytes.extend(models);
        bytes
    }

    fn style_planner() -> State {
        let mut state = planner();
        state.step = 3;
        state.rectangle = Some([0, 0, 3, 3]);
        state.height = 9;
        state.styles.qualities = std::array::from_fn(|_| vec![0x10, 0x20, 0x30]);
        state
    }

    fn assert_displayed_style_is_requested(state: &State, expected: i32) {
        let choice = state.choices[state.quality];
        assert_eq!(choice, expected);
        assert!(choice >= 0 && (choice as usize) < state.design_count());
        let variants = &state.styles.qualities[state.quality];
        assert_eq!(
            state.request().unwrap().packed_model,
            variants[choice as usize % variants.len()]
                + (((choice as usize / variants.len()) as u32) << 16)
        );
    }

    #[test]
    fn quality_buttons_request_hand_on_hover_and_hold_only_when_enabled() {
        for [l, t, r, b] in QUALITY {
            let mut state = style_planner();
            state.pointer(Some([(l + r) as i32, (t + b) as i32]));
            assert!(state.enabled_cursor_hover());
            state.mouse(true);
            assert!(state.enabled_cursor_hover());
            state.pointer(Some([700, 700]));
            assert!(
                state.enabled_cursor_hover(),
                "held quality keeps the hand off button"
            );
            state.pointer(None);
            assert!(
                state.enabled_cursor_hover(),
                "capture survives a missing pointer sample"
            );
            state.mouse(false);
            assert!(
                !state.enabled_cursor_hover(),
                "release clears cursor capture"
            );
            state.pointer(Some([(l + r) as i32, (t + b) as i32]));
            assert!(state.enabled_cursor_hover());
            state.message = Some(7);
            assert!(!state.enabled_cursor_hover());
            state.message = None;
            state.kind = 2;
            assert!(!state.enabled_cursor_hover());
            state.kind = 1;
            state.close = true;
            assert!(!state.enabled_cursor_hover());
            state.close = false;
            state.pointer(None);
            assert!(!state.enabled_cursor_hover());
        }
    }

    #[test]
    fn quality_radios_select_once_on_press_and_keep_selection_on_any_release() {
        for (quality, &[l, t, r, b]) in QUALITY.iter().enumerate() {
            let mut state = style_planner();
            state.sync_model_variants(&style_models()).unwrap();
            state.quality = (quality + 1) % 3;
            state.choices = [1, 2, 3];
            state.quote = Some(BuildInspection {
                total: 1234.,
                category_locked: false,
                placement_allowed: true,
                affordable: true,
                preview: None,
                submitted: false,
                command: openmt2001::construction::Command {
                    category: 0,
                    rectangle: [0, 0, 3, 3],
                    height: 9,
                    kind: 1,
                    business: BAKERY,
                    variation: 0,
                    quality: state.quality as i8,
                    owner: 1,
                    components: [0.; 4],
                },
            });
            state.preview_phase = Some(9);
            state.preview_draws = 1;
            let point = [(l + r) as i32, (t + b) as i32];
            state.pointer(Some(point));
            assert!(state.mouse(true), "quality {quality} activates on press");
            assert_eq!(state.quality, quality);
            assert_displayed_style_is_requested(&state, state.choices[quality]);
            assert_eq!(state.choices, [1, 2, 3]);
            assert!(state.needs_quote);
            assert!(state.quote.is_none(), "press invalidates the old price");
            assert_eq!(state.preview_phase, None);
            assert_eq!(state.preview_draws, 0);

            // Simulate the quote/preview having caught up while held. Further
            // samples, including re-entry, must not invalidate them again.
            state.needs_quote = false;
            state.preview_phase = Some(9);
            state.preview_draws = 1;
            for held_point in [Some(point), Some([350, 470]), Some(point), None] {
                state.pointer(held_point);
                assert!(!state.mouse(true));
                assert_eq!(state.quality, quality);
                assert!(!state.needs_quote);
                assert_eq!(state.preview_phase, Some(9));
                assert_eq!(state.preview_draws, 1);
            }
            assert!(!state.mouse(false), "release outside the window is silent");
            assert_eq!(state.quality, quality);
            for release_point in [point, [350, 470]] {
                state.pointer(Some(point));
                assert!(state.mouse(true));
                state.needs_quote = false;
                state.pointer(Some(release_point));
                assert!(!state.mouse(false));
                assert_eq!(state.quality, quality);
                assert!(!state.needs_quote);
                assert_eq!(state.choices, [1, 2, 3]);
            }
        }
    }

    #[test]
    fn quality_radios_ignore_drag_in_and_unavailable_controls() {
        let point = [196, 355];
        for (step, kind, message) in [(2, 1, None), (3, 2, None), (3, 1, Some(1201))] {
            let mut state = style_planner();
            state.step = step;
            state.kind = kind;
            state.message = message;
            state.pointer(Some(point));
            assert!(!state.mouse(true));
            assert!(!state.mouse(false));
            assert_eq!(state.quality, 0);
            assert!(!state.needs_quote);
        }
        let mut state = style_planner();
        state.pointer(Some([350, 470]));
        assert!(!state.mouse(true));
        state.pointer(Some(point));
        assert!(!state.mouse(false));
        assert_eq!(state.quality, 0);
        assert!(!state.needs_quote);
    }

    #[test]
    fn build_style_selection_tracks_floor_quality_and_plate_counts() {
        let models = style_models();
        for change in 0..3 {
            let mut state = style_planner();
            state.sync_model_variants(&models).unwrap();
            assert_eq!(state.design_count(), 9);
            state.choices = [8; 3];
            assert_displayed_style_is_requested(&state, 8);
            match change {
                0 => state.height = 3,
                1 => state.quality = 2,
                _ => state.rectangle = Some([0, 0, 2, 3]),
            }
            state.changed();
            state.sync_model_variants(&models).unwrap();
            assert_eq!(state.design_count(), 6);
            assert_displayed_style_is_requested(&state, 5);
            assert_eq!(state.choices[1], 8, "inactive quality retains its choice");
            assert!(
                state.needs_quote,
                "corrected choice needs an authoritative quote"
            );
        }
    }

    #[test]
    fn build_style_selection_keeps_valid_choices_when_counts_change() {
        let models = style_models();
        let mut state = style_planner();
        state.choices = [2; 3];
        state.sync_model_variants(&models).unwrap();
        assert_displayed_style_is_requested(&state, 2);
        state.height = 3;
        state.changed();
        state.sync_model_variants(&models).unwrap();
        assert_displayed_style_is_requested(&state, 2);
        state.height = 9;
        state.changed();
        state.sync_model_variants(&models).unwrap();
        assert_displayed_style_is_requested(&state, 2);
    }

    #[test]
    fn preview_lifecycle_back_and_drop_release_through_the_worker_mailbox() {
        let (sender, requests) = mpsc::channel();
        let mut state = planner();
        state.release_preview = Some(Box::new(move || {
            let _ = sender.send(());
        }));
        let worker = std::thread::spawn(move || {
            let mut categories = [[0; 380]; 52];
            let mut records = vec![[0; 916]; 600];
            openmt2001::building_pool::reset(&mut records, &mut [0; 916]).unwrap();
            let command = openmt2001::construction::Command {
                category: 0,
                rectangle: [0, 0, 1, 1],
                height: 3,
                kind: 0,
                business: 7,
                variation: 0,
                quality: 0,
                owner: 1,
                components: [0.; 4],
            };
            for _ in 0..2 {
                openmt2001::construction_preview::reserve(
                    &mut categories,
                    &mut records,
                    &command,
                    30.,
                )
                .unwrap();
                assert!(!openmt2001::ai_messages::offers::execution::placement(
                    &categories[0],
                    [0, 0, 2, 2],
                ));
                requests
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .unwrap();
                openmt2001::construction_preview::take(&mut categories, &mut records).unwrap();
                assert!(openmt2001::ai_messages::offers::execution::placement(
                    &categories[0],
                    [0, 0, 2, 2],
                ));
            }
        });
        state.step = 3;
        let [left, top, ..] = STEP_BACK[2];
        state.pointer(Some([left as i32 * 2 + 2, top as i32 * 2 + 2]));
        state.mouse(true);
        state.mouse(false);
        assert_eq!(state.step, 2);
        drop(state);
        worker.join().unwrap();
    }

    /// Pointer over the centre of lot cell (x, y) of the synthetic grid.
    fn over(state: &mut State, x: i32, y: i32) {
        state.pointer(Some([120 + 40 * x, 120 + 40 * y]));
    }

    #[test]
    fn step_three_opens_at_one_by_one() {
        assert_eq!(PlateCells::default().label(), "1 x 1");
        assert_eq!(planner().plate_cells.label(), "1 x 1");
    }

    #[test]
    fn drag_updates_the_size_live() {
        let mut state = planner();
        over(&mut state, 0, 0);
        state.mouse(true);
        assert_eq!(state.plate_cells.label(), "1 x 1");
        over(&mut state, 1, 0);
        assert_eq!(state.plate_cells.label(), "2 x 1");
        over(&mut state, 2, 3);
        assert_eq!(state.plate_cells.label(), "3 x 4");
        // Without a held button the pointer no longer moves the plate.
        let mut idle = planner();
        over(&mut idle, 4, 4);
        assert_eq!(idle.plate_cells.label(), "1 x 1");
    }

    #[cfg(feature = "capture")]
    #[test]
    fn held_plate_opacity_is_independent_of_rendered_frame_count() {
        verify_held_plate_opacity(None);
    }

    #[cfg(feature = "capture")]
    #[test]
    #[ignore = "requires original executable and business settings"]
    fn held_plate_opacity_with_original_business_limits() {
        let executable = fs::read(openmt2001::fixtures::path("EXE")).unwrap();
        let image = openmt2001::pe::PeImage::parse(&executable).unwrap();
        let mut state = openmt2001::business_script::State::from_v14(&image).unwrap();
        let commodities = openmt2001::commodity_script::State::from_v14(&image, [0; 5]).unwrap();
        let mut runtime = openmt2001::lua4::Runtime::new().unwrap();
        let bindings =
            openmt2001::business_script::Bindings::register(&mut runtime, &image, 100).unwrap();
        let source = fs::read(openmt2001::fixtures::path("BUSINESS_SETTINGS")).unwrap();
        runtime
            .execute("business settings", &source, &mut |id, args| {
                bindings.handle(id, args, &mut state, &commodities)
            })
            .unwrap();
        verify_held_plate_opacity(Some(state.info));
    }

    #[cfg(feature = "capture")]
    fn verify_held_plate_opacity(catalog: Option<openmt2001::business_pool::BusinessCatalog>) {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let scratch = openmt2001::fixtures::ScratchDirectory::new("HELD_PLATE");
        let path = scratch.0.join("plate.png");
        for (allowed, expected_pixel) in [(true, [131u8, 132, 134, 255]), (false, [131, 4, 6, 255])]
        {
            let mut state = planner();
            if let Some(catalog) = &catalog {
                state.context.catalog = catalog.clone();
            }
            let last = (0..6)
                .flat_map(|x| (0..6).map(move |y| [x, y]))
                .find(|&[x, y]| state.footprint_allowed([0, 0, x, y]) == allowed)
                .expect("business has valid and invalid footprint sizes");
            over(&mut state, 0, 0);
            state.mouse(true);
            over(&mut state, last[0], last[1]);
            let rectangle = [0, 0, last[0], last[1]];
            assert_eq!(state.footprint_allowed(rectangle), allowed);
            let mut first_frame = None;
            for frame in 1..=17 {
                let plate = state.grid_overlay(&renderer).unwrap().unwrap();
                crate::capture_test::capture_standalone(&renderer, &plate, path.to_str().unwrap());
                let png = fs::read(&path).unwrap();
                if let Some(first) = &first_frame {
                    assert_eq!(&png, first, "held frame {frame}, allowed={allowed}");
                } else {
                    let mut reader = png::Decoder::new(std::io::Cursor::new(&png))
                        .read_info()
                        .unwrap();
                    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
                    let info = reader.next_frame(&mut pixels).unwrap();
                    // Cell (0,0), away from edges: alpha 128 over the renderer's
                    // clear colour, with white or red according to eligibility.
                    let x = 60 * info.width / 640;
                    let y = 60 * info.height / 480;
                    let offset = ((y * info.width + x) * 4) as usize;
                    for (&actual, expected) in pixels[offset..offset + 4].iter().zip(expected_pixel)
                    {
                        assert!(actual.abs_diff(expected) <= 1, "{actual} != {expected}");
                    }
                    first_frame = Some(png);
                }
                assert_eq!(state.plate_cells.rectangle(), rectangle);
            }
            state.mouse(false);
            assert!(state.grid_overlay(&renderer).unwrap().is_none());
            assert_eq!(state.placement_choices_pending, allowed);
            assert_eq!(state.rectangle, allowed.then_some(rectangle));
        }
    }

    #[test]
    fn held_plate_retains_rectangle_colour_and_pulse_over_construction_panel() {
        for allowed in [true, false] {
            let mut state = planner();
            let last = (0..6)
                .flat_map(|x| (0..6).map(move |y| [x, y]))
                .find(|&[x, y]| state.footprint_allowed([0, 0, x, y]) == allowed)
                .unwrap();
            over(&mut state, 0, 0);
            state.mouse(true);
            over(&mut state, last[0], last[1]);
            let plate = state.plate_rectangle_color().unwrap().unwrap();
            assert_eq!(plate.0, [0, 0, last[0], last[1]]);
            assert_eq!(plate.1, if allowed { 0x80ff_ffff } else { 0x80ff_0000 });
            let pulse = (state.plate_alpha, state.plate_delta);
            // This synthetic planner has its panel away from the synthetic lot.
            state.input_bounds = [400., 300., 600., 450.];
            state.pointer(Some([900, 700]));
            assert!(state.parent_hit(state.pointer.unwrap()));
            for _ in 0..4 {
                assert_eq!(state.plate_rectangle_color().unwrap(), Some(plate));
                assert_eq!((state.plate_alpha, state.plate_delta), pulse);
            }
            state.mouse(false);
            assert_eq!(state.plate_rectangle_color().unwrap(), None);
        }
    }

    #[test]
    fn illegal_release_keeps_the_last_size_and_stays_at_step_three() {
        let mut state = planner();
        over(&mut state, 0, 0);
        state.mouse(true);
        over(&mut state, 2, 3);
        assert!(!state.mouse(false));
        assert_eq!(state.step, 2);
        assert_eq!(state.rectangle, None);
        assert!(!state.placement_choices_pending);
        assert_eq!(state.plate_cells.label(), "3 x 4");
        // The kept size stays put until the next press.
        over(&mut state, 5, 5);
        assert_eq!(state.plate_cells.label(), "3 x 4");
    }

    #[test]
    fn legal_release_keeps_its_size_and_asks_for_the_design_choices() {
        let mut state = planner();
        over(&mut state, 0, 0);
        state.mouse(true);
        over(&mut state, 1, 1);
        state.mouse(false);
        assert_eq!(state.rectangle, Some([0, 0, 1, 1]));
        assert!(state.placement_choices_pending);
        assert_eq!(state.plate_cells.label(), "2 x 2");
    }

    #[test]
    fn returning_to_step_three_resets_the_size() {
        let mut state = planner();
        state.plate_cells.press(8);
        state.plate_cells.track(24);
        state.step = 3;
        // The drag-back arrow returns to the base-plate step.
        let [left, top, ..] = STEP_BACK[2];
        state.pointer(Some([left as i32 * 2 + 2, top as i32 * 2 + 2]));
        state.mouse(true);
        state.mouse(false);
        assert_eq!(state.step, 2);
        assert_eq!(state.plate_cells.label(), "1 x 1");
    }

    #[test]
    fn completed_choice_region_arrow_and_circle_return_on_release() {
        for step in 0..3 {
            for (control, bounds) in [
                (Some(100 + step as u32), STEP_CHOICES[step]),
                ((step == 2).then_some(89), STEP_BACK[step]),
                (None, STEPS[step]),
            ] {
                let mut state = planner();
                state.step = 3;
                state.plate_cells = PlateCells { first: 8, last: 24 };
                state.preview_phase = Some(9);
                state.preview_draws = 1;
                let point = [
                    (bounds[0] + bounds[2]) as i32,
                    (bounds[1] + bounds[3]) as i32,
                ];
                state.pointer(Some(point));
                if let Some(control) = control {
                    assert_eq!(state.tutorial_control_at(), Some(control));
                }
                assert!(!state.mouse(true), "mode3 waits for release");
                assert!(
                    state.pointer_click_cue(),
                    "transparent children cue on press"
                );
                assert!(!state.pointer_click_cue());
                assert_eq!(state.step, 3);
                assert_eq!(state.take_tutorial_control(), None);
                assert!(state.mouse(false));
                // 0x423900 -> 0x4229f0 auto-selects this fixture's sole
                // nonretail use on re-entry; a release still fires only once.
                assert_eq!(state.step, if step == 1 { 2 } else { step });
                assert_eq!(state.preview_phase, None);
                assert_eq!(state.preview_draws, 0);
                assert_eq!(state.take_tutorial_control(), (step == 2).then_some(89));
                assert_eq!(state.take_tutorial_control(), None);
                if step == 2 {
                    assert_eq!(state.plate_cells, PlateCells::default());
                }
                assert!(!state.mouse(false), "release does not repeat the callback");
            }
        }
    }

    #[test]
    fn completed_footprint_region_is_separate_from_text_and_other_back_controls() {
        let region = [200, 210];
        let arrow = [350, 210];
        let text = [370, 210];
        for (press, release) in [
            (region, text),
            (text, region),
            (region, arrow),
            (arrow, region),
            (region, [200, 155]),
        ] {
            let mut state = planner();
            state.step = 3;
            state.pointer(Some(press));
            state.mouse(true);
            state.pointer(Some(release));
            assert!(
                !state.mouse(false),
                "cross-control release must not navigate"
            );
            assert_eq!(state.step, 3);
            assert_eq!(state.take_tutorial_control(), None);
        }
        let mut state = planner();
        state.step = 3;
        state.pointer(Some(text));
        assert_eq!(state.tutorial_control_at(), Some(90));
        state.mouse(true);
        assert!(!state.pointer_click_cue(), "text child is silent");
        assert!(!state.mouse(false));
        state.pointer(Some(region));
        assert_eq!(state.tutorial_control_at(), Some(102));
        for step in 0..3 {
            state.step = step;
            assert_eq!(state.tutorial_control_at(), None);
            state.mouse(true);
            assert!(!state.pointer_click_cue());
            state.mouse(false);
            assert_eq!(state.step, step, "footprint region is hidden before stage3");
            assert_eq!(state.take_tutorial_control(), None);
        }
    }
}

#[cfg(test)]
mod type_list_tests {
    use super::*;

    fn planner(landlord: u8) -> State {
        let mut rows = [[0; openmt2001::business_pool::BUSINESS_INFO_SIZE];
            openmt2001::business_pool::BUSINESS_INFO_COUNT];
        for (id, kind) in [(0, 0u32), (42, 1), (44, 2)] {
            rows[id][0x0c..0x10].copy_from_slice(&kind.to_le_bytes());
            rows[id][0x30] = 1;
            rows[id][0x5c] = 9;
        }
        let mut category_record = [0; 0x17c];
        category_record[5] = landlord;
        category_record[0x78..0x7c].copy_from_slice(&2u32.to_le_bytes());
        let context = Context {
            category: 0,
            category_record,
            catalog: openmt2001::business_pool::BusinessCatalog::from_rows(rows),
            products: [[[0; 2]; 6]; 45],
            commodities: [[0; 0x1c]; 32],
            current_owner: 1,
            player_active: true,
            category_owners: [0; 52],
            players: Vec::new(),
            era: 0,
        };
        assets().open(context).unwrap()
    }

    fn assets() -> Assets {
        Assets {
            base: Vec::new(),
            textures: Vec::new(),
            fonts: std::array::from_fn(|_| Vec::new()),
            tabs: std::array::from_fn(|_| Vec::new()),
            strings: Vec::new(),
            styles: vec![Styles::default()],
            order: std::array::from_fn(|id| id as u32),
            block_titles: [None; 52],
            title_bounds: [30., 5., 190., 28.],
            special_residential_groups: [[-1; 4]; 52],
            text_colors: [0; 17],
            entry_bounds: [0.; 4],
            input_bounds: [0., 0., 200., 300.],
        }
    }

    #[test]
    fn use_preview_clears_on_headings_separators_and_pointer_exit() {
        let mut state = planner(1);
        state.step = 1;
        state.display_rows = vec![
            BusinessRow::Business(7),
            BusinessRow::Heading(101),
            BusinessRow::Separator,
            BusinessRow::Business(9),
        ];
        for (row, expected) in [(0, Some(7)), (1, None), (3, Some(9)), (2, None)] {
            state.pointer(Some([
                100,
                (2. * (BUSINESS_ROW_TOP + row as f32 * BUSINESS_ROW_HEIGHT + 2.)) as i32,
            ]));
            assert_eq!(state.preview_business, expected);
        }
        state.pointer(Some([100, (2. * (BUSINESS_ROW_TOP + 2.)) as i32]));
        assert_eq!(state.preview_business, Some(7));
        state.pointer(None);
        assert_eq!(state.preview_business, None);
    }
    #[test]
    fn use_preview_follows_stationary_pointer_after_scroll_and_service() {
        let mut state = planner(1);
        state.step = 1;
        state.display_rows = (0..20).map(BusinessRow::Business).collect();
        state.pointer(Some([100, (2. * (BUSINESS_ROW_TOP + 2.)) as i32]));
        assert_eq!(state.preview_business, Some(0));
        state.scroll(-1);
        assert_eq!(state.preview_business, Some(1));
        // A current row can also change during the parent service.
        state.display_rows[1] = BusinessRow::Heading(102);
        state.held_update();
        assert_eq!(state.preview_business, None);
        state.pointer(Some([
            (BUSINESS_DOWN[0] + BUSINESS_DOWN[2]) as i32,
            (BUSINESS_DOWN[1] + BUSINESS_DOWN[3]) as i32,
        ]));
        state.mouse(true);
        state.held_update();
        assert_eq!(
            state.preview_business, None,
            "scroll-arrow hover has no commodity preview"
        );
        state.mouse(false);
    }

    #[test]
    fn planner_keeps_supplied_styles_for_late_and_invalid_eras() {
        let mut assets = assets();
        assets.styles = (0..8)
            .map(|era| Styles {
                qualities: std::array::from_fn(|quality| vec![era * 16 + quality as u32]),
            })
            .collect();
        for era in [0, 1, 6, 7, 8, 9, 15, i32::MAX as u32, u32::MAX] {
            let mut context = planner(1).context.clone();
            context.era = era;
            let state = assets.open(context).unwrap();
            assert!(!state.close);
            assert_eq!(state.context.era, era, "the calendar must remain unchanged");
            assert_eq!(
                state.styles.qualities,
                assets.styles[era.min(7) as usize].qualities
            );
        }
    }

    fn click(state: &mut State, point: [i32; 2]) -> bool {
        state.pointer(Some(point));
        let pressed = state.mouse(true);
        let held = state.service_held();
        state.mouse(false) || held || pressed
    }

    #[test]
    fn title_draw_uses_block_colour_and_base_plus_three_caption() {
        let mut assets = assets();
        assets.tabs[0] = ui::synthetic_text_font(4, 6);
        assets.text_colors[0] = 0xffffffff;
        assets.strings = vec![Vec::new(); 4];
        assets.strings[0] = b"WILLOW PARADE".iter().map(|b| b - 32).collect();
        assets.strings[3] = b"WILLOW".iter().map(|b| b - 32).collect();
        assets.block_titles[0] = Some(block_title_id(0));
        let mut state = planner(1);
        for color in [0xff492c58u32, 0xff0168ad] {
            state.context.category_record[0x94..0x98].copy_from_slice(&color.to_le_bytes());
            let mut glyphs = vec![Surface::solid(); 2];
            let backing = assets.paint_title(&state.context, &mut glyphs).unwrap();
            let mut expected = Surface::solid();
            expected.rect(
                assets.title_bounds,
                [
                    color,
                    color,
                    (color & 0xffffff) | 0x55000000,
                    (color & 0xffffff) | 0x55000000,
                ],
            );
            assert_eq!(backing.vertices, expected.vertices);
            assert_eq!(backing.alpha, expected.alpha);
            let mut short = vec![Surface::solid(); 2];
            ui::text_widget_style4(
                &mut short,
                &assets.tabs[0],
                &assets.strings[3],
                [40.403656, 5.6, 175.66975, 28.],
                0xffffffff,
            )
            .unwrap();
            assert!(!glyphs[0].vertices.is_empty());
            assert_eq!(glyphs[0].vertices, short[0].vertices);
            assert_eq!(glyphs[1].vertices, short[1].vertices);
        }
    }

    #[test]
    fn accept_keeps_white_text_before_selection_and_ignores_clicks() {
        let mut assets = assets();
        assets.tabs[3] = ui::synthetic_text_font(4, 6);
        assets.text_colors[0] = 0xffffffff;
        assets.strings = vec![vec![1]; 1512];
        assets.textures = (0..144)
            .map(|id| {
                let mut texture = Surface::solid();
                texture.pixels[0] = id;
                texture
            })
            .collect();
        let mut state = planner(1);
        for step in 0..4 {
            state.step = step;
            state.pointer = None;
            let mut surfaces = Vec::new();
            let mut glyphs = vec![Surface::solid(); 2];
            assets
                .paint_buttons(&state, &mut surfaces, &mut glyphs)
                .unwrap();
            assert_eq!(surfaces[1].pixels[0], if step < 3 { 143 } else { 79 });
            assert!(!glyphs[0].vertices.is_empty());
            assert!(
                glyphs
                    .iter()
                    .flat_map(|page| &page.vertices)
                    .all(|v| v[3..6] == [1.; 3])
            );
            assert!(!click(&mut state, [140, 552]));
            assert_eq!(state.step, step);
            assert!(!state.submit);
        }
    }

    #[test]
    fn action_captions_use_button_font_and_center_for_every_state() {
        let mut assets = assets();
        assets.tabs[1] = ui::synthetic_text_font(3, 5);
        assets.tabs[3] = ui::synthetic_text_font(7, 11);
        assets.text_colors[0] = 0xffffffff;
        assets.strings = vec![Vec::new(); 1512];
        assets.strings[1436] = b"Back".iter().map(|b| b - 32).collect();
        assets.strings[1511] = b"Go".iter().map(|b| b - 32).collect();
        assets.textures = vec![Surface::solid(); 144];
        let mut state = planner(1);
        for step in 0..4 {
            state.step = step;
            for bounds in [CANCEL, ACCEPT] {
                let center = [(bounds[0] + bounds[2]) / 2., (bounds[1] + bounds[3]) / 2.];
                for (pointer, pressed) in [
                    (None, None),
                    (Some(center), None),
                    (Some(center), Some(center)),
                ] {
                    state.pointer = pointer;
                    state.pressed = pressed;
                    let mut surfaces = Vec::new();
                    let mut glyphs = vec![Surface::solid(); 2];
                    assets
                        .paint_buttons(&state, &mut surfaces, &mut glyphs)
                        .unwrap();
                    let mut expected = vec![Surface::solid(); 2];
                    for (rect, label) in [(CANCEL, 1436), (ACCEPT, 1511)] {
                        ui::text_widget_style4(
                            &mut expected,
                            &assets.tabs[3],
                            &assets.strings[label],
                            rect,
                            assets.text_colors[0],
                        )
                        .unwrap();
                    }
                    assert!(!glyphs[0].vertices.is_empty());
                    assert_eq!(glyphs[0].vertices, expected[0].vertices);
                    assert_eq!(glyphs[1].vertices, expected[1].vertices);
                }
            }
        }
    }

    #[test]
    fn non_landlords_get_two_compact_rows_and_cannot_click_landscape() {
        for landlord in [0, 2] {
            let mut state = planner(landlord);
            assert_eq!(visible_types(&state.context).collect::<Vec<_>>(), [0, 1]);
            // The 640x480 panel is scaled by 1.6 at 1024x768.
            for row in 0..2 {
                assert_eq!(type_text_bounds(row)[..2], [33., 44. + 11. * row as f32]);
                let [_, top, _, bottom] = type_row_bounds(row);
                assert!(((bottom - top) * 1.6 - 17.6).abs() < 0.001);
                assert_eq!(state.type_at([100., top + 5.]), Some(row));
            }
            // Landscape's businesses still exist: ownership controls the list.
            assert_eq!(state.type_businesses[2], [44]);
            state.pointer(Some([200, 144]));
            assert_eq!(state.tutorial_control_at(), None);
            state.mouse(true);
            assert!(!state.pointer_click_cue());
            assert!(!state.mouse(false));
            assert_eq!(state.step, 0);
            assert_eq!(
                state.type_at([100., TYPE_LIST[1] + 2. * TYPE_ROW_HEIGHT]),
                None
            );
            assert!(
                !click(&mut state, [200, 212]),
                "old Landscape bounds are empty"
            );
            assert!(click(&mut state, [200, 122]));
            assert_eq!((state.kind, state.business, state.step), (1, Some(42), 2));
        }
    }

    #[test]
    fn landlord_gets_three_compact_rows_including_clickable_landscape() {
        let mut state = planner(1);
        assert_eq!(visible_types(&state.context).collect::<Vec<_>>(), [0, 1, 2]);
        assert_eq!(type_text_bounds(2)[..2], [33., 66.]);
        state.pointer(Some([200, 144]));
        assert_eq!(state.tutorial_control_at(), Some(86));
        state.mouse(true);
        assert!(state.service_held());
        assert!(!state.mouse(false));
        assert_eq!((state.kind, state.business, state.step), (2, Some(44), 2));
    }

    #[test]
    fn type_population_matches_original_catalog_activation_gates() {
        for landlord in [0, 1, 2] {
            let mut state = planner(landlord);
            state.context.catalog.row_mut(42).unwrap()[0x30] = 0;
            state.context.catalog.row_mut(44).unwrap()[0x30] = 0;
            assert_eq!(
                visible_types(&state.context).collect::<Vec<_>>(),
                if landlord == 1 { vec![0, 1] } else { vec![0] }
            );
        }
    }

    #[test]
    fn type_list_selects_on_first_held_entry_and_consumes_the_press() {
        for (point, kind, business, step) in [
            ([200, 100], 0, None, 1),
            ([200, 122], 1, Some(42), 2),
            ([200, 144], 2, Some(44), 2),
        ] {
            let mut state = planner(1);
            state.pointer(Some(point));
            state.mouse(true);
            assert_eq!(state.step, 0, "press precedes phase5");
            assert!(state.service_held());
            assert_eq!(
                (state.kind, state.business, state.step),
                (kind, business, step)
            );
            assert_eq!(state.take_tutorial_control(), Some(86));
            assert!(!state.service_held(), "one selection per press");
            state.pointer(None);
            assert!(!state.mouse(false));
            assert_eq!(
                (state.kind, state.business, state.step),
                (kind, business, step)
            );
            assert_eq!(state.take_tutorial_control(), None);
        }
        let mut state = planner(1);
        state.pointer(None);
        state.mouse(true);
        assert!(!state.service_held());
        state.pointer(Some([200, 122]));
        assert!(
            state.service_held(),
            "first held entry selects the current row"
        );
        assert_eq!(state.kind, 1);
    }

    #[test]
    fn use_list_selects_enabled_rows_on_hold_and_release_never_selects() {
        let mut state = planner(1);
        assert!(click(&mut state, [200, 100]));
        assert_eq!(state.take_tutorial_control(), Some(86));
        state.display_rows = vec![BusinessRow::Heading(1526), BusinessRow::Business(0)];
        let heading = business_row_points().next().unwrap();
        let business = business_row_points().nth(1).unwrap();
        state.pointer(Some(heading));
        state.mouse(true);
        assert!(!state.service_held(), "heading is disabled");
        assert_eq!(state.step, 1);
        state.pointer(Some(business));
        assert!(state.service_held());
        assert_eq!((state.step, state.business), (2, Some(0)));
        assert_eq!(state.take_tutorial_control(), Some(87));
        assert!(!state.service_held());
        state.pointer(None);
        assert!(!state.mouse(false));
        assert_eq!((state.step, state.business), (2, Some(0)));
        assert_eq!(state.take_tutorial_control(), None);
        state.step = 1;
        state.business = None;
        state.pointer(Some(business));
        state.mouse(true);
        assert!(!state.mouse(false));
        assert_eq!(state.business, None, "release itself does not select");
        state.mouse(true);
        state.cancel_press();
        assert!(!state.service_held());
        assert_eq!(
            state.business, None,
            "focus/modal cancellation retires the hold"
        );
    }

    #[test]
    fn click_ending_before_a_frame_never_selects_a_row() {
        let mut state = planner(1);
        state.pointer(Some([200, 100]));
        state.mouse(true);
        assert!(!state.mouse(false));
        state.pointer(Some([700, 700]));
        assert!(
            !state.service_held(),
            "the held phase never sampled this press"
        );
        assert_eq!(state.step, 0);
        assert_eq!(state.take_tutorial_control(), None);
        state.step = 1;
        state.display_rows = vec![BusinessRow::Business(0)];
        state.pointer(Some(business_row_points().next().unwrap()));
        state.mouse(true);
        state.mouse(false);
        assert!(!state.service_held());
        assert_eq!((state.step, state.business), (1, None));
        assert_eq!(state.take_tutorial_control(), None);
    }

    #[test]
    fn serviced_or_cancelled_press_is_not_replayed_after_release() {
        // A frame saw this press away from the rows, then it was dragged off.
        let mut state = planner(1);
        state.pointer(Some([700, 700]));
        state.mouse(true);
        assert!(!state.service_held());
        state.pointer(Some([200, 100]));
        state.mouse(false);
        assert!(!state.service_held());
        assert_eq!(state.step, 0);
        // Focus loss or a modal between release and frame drops the click.
        state.mouse(true);
        state.mouse(false);
        state.cancel_press();
        assert!(!state.service_held());
        assert_eq!(state.step, 0);
    }

    #[test]
    fn tutorial_business_choice_rejects_wrong_rows_and_accepts_required_rows() {
        // Original 425034 emits event87 before 42504d..425060 checks the
        // required Use index. Rejection must leave the planner at step 1.
        for required in [1, 4, 12] {
            let mut state = planner(1);
            state.step = 1;
            state.display_rows = vec![BusinessRow::Heading(1526)];
            state
                .display_rows
                .extend((0..14).map(BusinessRow::Business));
            state.set_tutorial_build_use(required);
            for (row, point) in business_row_points().enumerate() {
                assert_eq!(business_row(point.map(|v| v as f32 / 2.)), Some(row));
            }
            let wrong = if required == 1 { 2 } else { 1 };
            let point = business_row_points().nth(wrong).unwrap();
            assert!(click(&mut state, point));
            assert_eq!(state.take_tutorial_control(), Some(87));
            assert_eq!(state.step, 1, "wrong use rejected for Use{required}");
            assert_eq!(state.business, None);
            if required as usize >= BUSINESS_ROWS {
                state.scroll(-100);
            }
            let visible = required as usize - state.scroll;
            let point = business_row_points().nth(visible).unwrap();
            assert!(click(&mut state, point));
            assert_eq!(state.take_tutorial_control(), Some(87));
            assert_eq!(state.step, 2, "required use admitted for Use{required}");
            assert_eq!(state.business, Some(required as u32 - 1));
        }
    }

    fn scrolling_list() -> State {
        let mut state = planner(1);
        state.step = 1;
        state.display_rows = (0..16).map(BusinessRow::Business).collect();
        state.set_tutorial_build_use(12);
        state
    }

    #[test]
    fn planner_list_scroll_tutorial_arrows_reach_required_row() {
        let mut state = scrolling_list();
        let point = |bounds: [f32; 4]| {
            [
                (bounds[0] + bounds[2]) as i32,
                (bounds[1] + bounds[3]) as i32,
            ]
        };
        for _ in 0..6 {
            state.pointer(Some(point(BUSINESS_DOWN)));
            assert_eq!(
                state.tutorial_input_control_at(),
                Some(87),
                "enabled list must admit its down arrow"
            );
            assert_eq!(state.tutorial_control_at(), None);
            assert!(state.mouse(true), "native arrow acts on press");
            // Camera suppression has no authority over this captured press.
            assert!(state.tutorial_control_pressed());
            state.pointer(Some(point(BUSINESS_DOWN)));
            assert!(!state.service_held(), "arrow must not select a business");
            assert!(!state.mouse(false), "release must not scroll twice");
            assert_eq!(state.take_tutorial_control(), None);
        }
        assert_eq!(state.scroll, 6);
        state.pointer(Some(point(BUSINESS_UP)));
        assert_eq!(state.tutorial_input_control_at(), Some(87));
        assert_eq!(state.tutorial_control_at(), None);
        assert!(click(&mut state, point(BUSINESS_UP)));
        assert_eq!(state.scroll, 5);
        assert!(click(&mut state, business_row_points().nth(7).unwrap()));
        assert_eq!((state.business, state.step), (Some(12), 2));
        assert_eq!(state.take_tutorial_control(), Some(87));
    }

    #[test]
    fn planner_list_scroll_tutorial_track_reaches_required_row() {
        let mut state = scrolling_list();
        let track = ui::slider_track(BUSINESS_SCROLL, true);
        let point = |y: f32| {
            [
                (BUSINESS_SCROLL[0] + BUSINESS_SCROLL[2]) as i32,
                (y * 2.) as i32,
            ]
        };
        state.pointer(Some(point(track[1] + 1.)));
        assert_eq!(
            state.tutorial_input_control_at(),
            Some(87),
            "enabled list must admit its track"
        );
        assert_eq!(state.tutorial_control_at(), None);
        state.mouse(true);
        state.pointer(Some(point(track[3] - 1.)));
        state.mouse(false);
        assert_eq!(state.scroll, 9, "native maximum retains one empty row");
        assert_eq!(state.take_tutorial_control(), None);
        assert!(click(&mut state, business_row_points().nth(3).unwrap()));
        assert_eq!((state.business, state.step), (Some(12), 2));
    }

    #[test]
    fn planner_list_scroll_tutorial_wheel_reaches_required_row() {
        let mut state = scrolling_list();
        state.pointer(Some(business_row_points().next().unwrap()));
        state.scroll_input(-6, true, true);
        assert_eq!(
            state.scroll, 6,
            "enabled list must receive wheel input over a tutorial prompt"
        );
        assert_eq!(state.take_tutorial_control(), None);
        assert!(click(&mut state, business_row_points().nth(6).unwrap()));
        assert_eq!((state.business, state.step), (Some(12), 2));
    }

    #[test]
    fn planner_list_scroll_normal_play_and_disabled_controls() {
        let mut state = scrolling_list();
        state.set_tutorial_build_use(999);
        assert!(click(&mut state, [360, 315]));
        assert_eq!(state.scroll, 1);
        state.scroll_input(-100, false, false);
        assert_eq!(state.scroll, 9, "native maximum retains one empty row");
        state.scroll_input(100, false, false);
        assert_eq!(state.scroll, 0);
        state.pointer(Some(business_row_points().next().unwrap()));
        state.scroll_input(-100, true, false);
        assert_eq!(state.scroll, 0, "disabled list must stay disabled");
        state.pointer(Some([800, 600]));
        state.scroll_input(-100, true, true);
        assert_eq!(state.scroll, 0, "tutorial wheel must be over the list");
        state.step = 0;
        state.scroll_input(-100, false, true);
        assert_eq!(state.scroll, 0, "other planner steps must not scroll");
    }

    #[test]
    fn business_list_uses_eight_whole_rows_at_the_original_pitch() {
        assert_eq!(BUSINESS_ROW_HEIGHT, 11.);
        assert!((BUSINESS_ROW_HEIGHT * 1.6 - 17.6).abs() < 0.001);
        assert_eq!(BUSINESS_ROWS, 8);
        let last_glyph_bottom = BUSINESS_ROW_TOP + 7. * BUSINESS_ROW_HEIGHT + 9.;
        assert!(last_glyph_bottom <= BUSINESS_LIST[3]);
        assert!(last_glyph_bottom + BUSINESS_ROW_HEIGHT > BUSINESS_LIST[3]);
        for row in 0..8 {
            let y = BUSINESS_ROW_TOP + row as f32 * 11.;
            assert_eq!(business_row([100., y + 1.]), Some(row));
            assert_eq!(business_row([100., y + 9.]), Some(row));
        }
        assert_eq!(
            business_row([100., 162.]),
            Some(7),
            "last row's lower inset"
        );
        assert_eq!(business_row([100., 163.]), None, "below the last whole row");
        assert_eq!(business_row([100., 164.]), None, "Provides heading");
    }

    #[test]
    fn retail_group_captions_use_mint_and_business_names_stay_cyan() {
        let mut assets = assets();
        assets.text_colors[16] = 0xff3afd87;
        assets.text_colors[9] = 0xff6ed1e1;
        for heading in [1526, 1527] {
            assert_eq!(
                assets.text_colors[BusinessRow::Heading(heading).text_color_index()],
                0xff3afd87
            );
        }
        for id in 0..45 {
            assert_eq!(
                assets.text_colors[BusinessRow::Business(id).text_color_index()],
                0xff6ed1e1
            );
        }
    }

    #[test]
    fn retail_scroll_arrows_wheel_and_drag_reach_the_final_empty_slot() {
        let mut state = planner(1);
        state.step = 1;
        state.display_rows = vec![BusinessRow::Heading(1526)];
        state.display_rows.extend((0..7).map(BusinessRow::Business));
        state.display_rows.push(BusinessRow::Separator);
        state.display_rows.push(BusinessRow::Heading(1527));
        state
            .display_rows
            .extend((7..12).map(BusinessRow::Business));
        // Fifteen real rows: the old last viewport was offset 7. Native
        // 4326d0 permits offset 8, with business11 in the penultimate slot.
        assert_eq!(state.business_scroll_maximum(), 8);
        state.scroll(-7);
        assert_eq!(state.scroll, 7);
        assert!(click(&mut state, [360, 312]));
        assert_eq!(state.scroll, 8);
        assert!(click(&mut state, [360, 312]));
        assert_eq!(state.scroll, 8, "down arrow clamps at the final slot");
        state.pointer(Some(business_row_points().last().unwrap()));
        assert_eq!(state.hovered_business(), None);
        assert!(!click(&mut state, business_row_points().last().unwrap()));
        assert_eq!(state.step, 1);
        state.pointer(Some(business_row_points().nth(6).unwrap()));
        assert_eq!(state.hovered_business(), Some(11));
        state.scroll(100);
        assert_eq!(state.scroll, 0);
        state.pointer(Some([360, 200]));
        state.mouse(true);
        state.pointer(Some([360, 298]));
        assert_eq!(state.scroll, 8, "held scrollbar reaches the same maximum");
        state.mouse(false);
        state.scroll(-100);
        assert_eq!(state.scroll, 8, "wheel clamps at the same maximum");
        let track = ui::slider_track(BUSINESS_SCROLL, true);
        let handle = ui::slider_handle(
            track,
            state.scroll as i32,
            state.business_scroll_maximum() as i32,
            true,
        );
        assert_eq!(track[3] - track[1], 59.);
        assert!(
            (handle[3] - handle[1] - 59. / 9.).abs() < 0.00001,
            "thumb uses nine offset bins"
        );
        assert_eq!(handle[3], track[3]);
        state.scroll = 8 - 5;
        assert!(!click(&mut state, business_row_points().nth(5).unwrap()));
        assert_eq!(state.step, 1, "separator stays disabled after scrolling");
        state.display_rows.truncate(7);
        assert_eq!(state.business_scroll_maximum(), 0);
        state.display_rows.push(BusinessRow::Business(7));
        assert_eq!(state.business_scroll_maximum(), 1, "exactly full list");
    }

    #[test]
    fn business_group_rows_keep_full_width_green_bands_after_scrolling() {
        for id in [1526, 1527] {
            for visible in 0..BUSINESS_ROWS {
                let (bounds, color) =
                    business_heading_band(BusinessRow::Heading(id), visible).unwrap();
                assert_eq!(bounds[0], BUSINESS_LIST[0]);
                assert_eq!(bounds[2], BUSINESS_LIST[2]);
                assert_eq!(bounds[1], 75.6 + visible as f32 * 11.);
                assert!((bounds[3] - bounds[1] - 10.).abs() < 0.00001);
                assert!(bounds[3] <= BUSINESS_LIST[3]);
                assert_eq!(color, 0xff01762f);
            }
        }
        assert_eq!(business_heading_band(BusinessRow::Business(0), 1), None);
        assert_eq!(business_heading_band(BusinessRow::Separator, 2), None);
    }

    #[test]
    fn business_hover_click_and_scroll_share_the_drawn_rows() {
        let mut state = planner(1);
        state.step = 1;
        state.display_rows = vec![BusinessRow::Heading(1526)];
        state
            .display_rows
            .extend((0..14).map(BusinessRow::Business));
        for visible in 1..8 {
            // State input coordinates are twice the 640x480 UI coordinates.
            let point = [200, (2. * (74. + visible as f32 * 11. + 4.)) as i32];
            state.pointer(Some(point));
            assert_eq!(state.hovered_business(), Some(visible as u32 - 1));
        }
        state.pointer(Some([200, 326]));
        assert_eq!(state.hovered_business(), None);
        state.scroll(-100);
        assert_eq!(state.scroll, 8);
        state.pointer(Some([200, 310]));
        assert_eq!(state.hovered_business(), None, "final slot is empty");
        assert!(!click(&mut state, [200, 310]));
        state.pointer(Some([200, 288]));
        assert_eq!(state.hovered_business(), Some(13));
        assert!(click(&mut state, [200, 288]));
        assert_eq!((state.business, state.step), (Some(13), 2));
        state.step = 1;
        state.scroll(100);
        assert_eq!(state.scroll, 0);
        assert!(!click(&mut state, [200, 156]), "heading is not selectable");
        assert!(
            !click(&mut state, [200, 326]),
            "below the list is not selectable"
        );
    }
}

// Inert resources for CPU input routing; never rendered or played.
#[cfg(test)]
impl Assets {
    pub fn routing_test_fixture() -> Self {
        Self {
            base: Default::default(),
            textures: Default::default(),
            fonts: std::array::from_fn(|_| Default::default()),
            tabs: std::array::from_fn(|_| Default::default()),
            strings: Default::default(),
            styles: Default::default(),
            order: std::array::from_fn(|_| Default::default()),
            block_titles: std::array::from_fn(|_| Default::default()),
            title_bounds: std::array::from_fn(|_| Default::default()),
            special_residential_groups: std::array::from_fn(|_| {
                std::array::from_fn(|_| Default::default())
            }),
            text_colors: std::array::from_fn(|_| Default::default()),
            entry_bounds: std::array::from_fn(|_| Default::default()),
            input_bounds: std::array::from_fn(|_| Default::default()),
        }
    }
}

#[cfg(test)]
impl State {
    /// An admitted synthetic quote; no game files, geometry layers or renderer.
    pub fn mouse_admission_test_fixture() -> Self {
        let mut assets = Assets::routing_test_fixture();
        assets.styles = vec![Styles {
            qualities: std::array::from_fn(|_| vec![0]),
        }];
        assets.special_residential_groups = [[-1; 4]; 52];
        assets.input_bounds = [0., 0., 200., 300.];
        let mut category_record = [0; 380];
        category_record[0x78..0x7c].copy_from_slice(&2u32.to_le_bytes());
        let context = Context {
            category: 19,
            category_record,
            catalog: openmt2001::business_pool::BusinessCatalog::from_rows(
                [[0; openmt2001::business_pool::BUSINESS_INFO_SIZE];
                    openmt2001::business_pool::BUSINESS_INFO_COUNT],
            ),
            products: [[[0; 2]; 6]; 45],
            commodities: [[0; 28]; 32],
            current_owner: 4,
            player_active: true,
            category_owners: [0; 52],
            players: vec![],
            era: 0,
        };
        let mut state = assets.open(context).unwrap();
        state.step = 3;
        state.kind = 1;
        state.business = Some(7);
        state.rectangle = Some([0, 0, 1, 1]);
        state.quote = Some(BuildInspection {
            total: 321.,
            category_locked: false,
            placement_allowed: true,
            affordable: true,
            submitted: false,
            preview: Some(openmt2001::scene::SceneBuilding {
                spec: openmt2001::scene::BuildingSpec {
                    block: "Alpha Street".into(),
                    lot: [0, 0, 2, 2],
                    height: 1,
                    kind: 1,
                    variation: 0,
                    quality: 0,
                    businesses: vec![],
                },
                block_id: 19,
                center: [0.; 2],
                selected: openmt2001::build_file::ModelMatch {
                    index: 0,
                    transposed: false,
                },
                model_variants: 1,
                angle: 0.,
                mirror: false,
                canonical_size: [2; 2],
                layers: vec![],
            }),
            command: openmt2001::construction::Command {
                category: 19,
                rectangle: [0, 0, 1, 1],
                height: 1,
                kind: 1,
                business: 7,
                variation: 0,
                quality: 0,
                owner: 4,
                components: [0.; 4],
            },
        });
        state.quote_request = Some(state.request().unwrap());
        assert!(state.can_submit());
        state
    }
}

#[cfg(test)]
mod confirmation_handoff_tests {
    use super::*;

    const ACCEPT_POINT: [i32; 2] = [140, 552];
    const MEDIUM_QUALITY_POINT: [i32; 2] = [197, 357];

    /// Window-mouse route: move, press, one service pass, release.
    fn click(state: &mut State, point: [i32; 2]) -> bool {
        state.pointer(Some(point));
        let pressed = state.mouse(true);
        let held = state.service_held();
        state.mouse(false) || held || pressed
    }

    #[test]
    fn edit_asks_for_its_quote_in_the_same_turn_and_never_shows_the_old_amount() {
        let mut state = State::mouse_admission_test_fixture();
        assert!(state.quote.is_some());
        assert!(!state.quote_pending());
        // The player picks another build quality through the mouse path.
        assert!(click(&mut state, MEDIUM_QUALITY_POINT));
        assert_eq!(state.quality, 1);
        assert!(
            state.quote.is_none(),
            "no amount of the previous form is kept on screen"
        );
        assert!(state.quote_pending());
        // The very next planner turn sends the request for this form.
        let (request, submit) = state.take_build_request().unwrap().unwrap();
        assert!(!submit);
        assert_eq!(request.quality, 1);
        assert_eq!(request.displayed_quote, 0., "no old price is sent along");
        assert!(state.quote_request.is_some());
    }

    #[test]
    fn accept_is_not_accepted_until_the_amount_of_the_form_is_shown() {
        for already_sent in [false, true] {
            let mut state = State::mouse_admission_test_fixture();
            let mut quote = state.quote.take().unwrap();
            state.height += 1;
            state.changed();
            let (_reply, receiver) = mpsc::channel();
            if already_sent {
                let _ = state.take_build_request().unwrap().unwrap();
                state.pending = Some(receiver);
            }
            // Accept is inert and drawn disabled while the amount is missing.
            assert!(state.quote_pending());
            assert!(!state.can_confirm());
            state.pointer(Some(ACCEPT_POINT));
            assert_eq!(state.tutorial_control_at(), None);
            state.mouse(true);
            assert!(!state.pointer_click_cue());
            assert!(!state.mouse(false));
            assert!(!state.submit, "the click is not queued");
            state.pending = None;
            // The amount comes back and is on screen: now Accept charges it.
            quote.total = 739.;
            state.quote_request = Some(state.request().unwrap());
            state.needs_quote = false;
            state.quote = Some(quote);
            assert!(!state.quote_pending());
            assert!(state.can_confirm());
            assert_eq!(state.tutorial_control_at(), Some(97));
            state.mouse(true);
            assert!(state.pointer_click_cue());
            assert!(state.mouse(false));
            assert!(state.submit);
            assert_eq!(state.take_tutorial_control(), Some(97));
            let (request, submit) = state.take_build_request().unwrap().unwrap();
            assert!(submit);
            assert_eq!(request.displayed_quote, 739.);
            assert!(!state.submit);
            assert!(state.take_build_request().unwrap().is_none());
        }
    }

    #[test]
    fn edit_after_the_amount_showed_disables_accept_again_until_the_new_amount() {
        let mut state = State::mouse_admission_test_fixture();
        assert!(state.can_confirm());
        assert!(click(&mut state, MEDIUM_QUALITY_POINT));
        assert!(!state.can_confirm());
        assert!(!click(&mut state, ACCEPT_POINT));
        assert!(!state.submit);
        let _ = state.take_build_request().unwrap().unwrap();
        // The request is out and unanswered (the planner stores the receiver
        // right after sending): still no Accept.
        let (_reply, receiver) = mpsc::channel();
        state.pending = Some(receiver);
        assert!(!state.can_confirm());
    }
}

#[cfg(test)]
mod confirmation_cancel_tests {
    use super::*;
    #[test]
    fn leaving_design_stage_cancels_a_queued_confirmation() {
        let mut state = State::mouse_admission_test_fixture();
        state.pointer(Some([140, 552]));
        state.mouse(true);
        state.mouse(false);
        assert!(state.submit);
        state.step = 2;
        assert!(state.take_build_request().unwrap().is_none());
        assert!(!state.submit);
    }
}
