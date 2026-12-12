//! Original Business Adjustment views over saved or live business records.
use openmt2001::business_pool::BusinessCatalog;
use openmt2001::content_path::ContentPath as _;
#[derive(Debug, Clone)]
pub struct Row {
    pub commodity: u32,
    pub name: u32,
    pub cost: f32,
    pub price: f32,
    pub yesterday: u16,
    pub wanted: i16,
    pub stock: u16,
    pub today: u16,
}
pub fn rows(
    record: &[u8; 544],
    info: &BusinessCatalog,
    commodities: &[[u8; 28]; 32],
    products: &[u32],
) -> Result<Vec<Row>, String> {
    let word = |at| u32::from_le_bytes(record[at..at + 4].try_into().unwrap());
    if word(0) != 0 {
        return Err("retail adjustment requires retail business".into());
    }
    let entry = info
        .row(word(4) as usize)
        .ok_or("adjustment business kind")?;
    let count = usize::from(entry[0x4c]);
    if count > 6 || products.len() != count {
        return Err("adjustment ordered catalog count".into());
    }
    let mut mask = 0u32;
    for &id in products {
        if id >= 32 || mask & (1 << id) != 0 {
            return Err("adjustment commodity identity".into());
        }
        mask |= 1 << id;
    }
    if mask != u32::from_le_bytes(entry[0x70..0x74].try_into().unwrap()) {
        return Err("default catalog order disagrees with saved mask".into());
    }
    let bank = usize::from(record[0x209]);
    if bank >= 4 {
        return Err("adjustment sales history bank".into());
    }
    let short = |at| u16::from_le_bytes(record[at..at + 2].try_into().unwrap());
    products
        .iter()
        .enumerate()
        .map(|(slot, &id)| {
            let commodity = &commodities[id as usize];
            let cost = f32::from_le_bytes(commodity[0x14..0x18].try_into().unwrap());
            let price = f32::from_bits(word(0x1ec + slot * 4));
            if !cost.is_finite() || !price.is_finite() {
                return Err("nonfinite saved adjustment display value".into());
            }
            let stock = 0x80 + slot * 0x34;
            Ok(Row {
                commodity: id,
                name: u32::from_le_bytes(commodity[8..12].try_into().unwrap()),
                cost,
                price,
                yesterday: short(stock + 2 + ((bank + 3) & 3) * 2),
                wanted: short(0x1e0 + slot * 2) as i16,
                stock: short(stock),
                today: short(stock + 2 + bank * 2),
            })
        })
        .collect()
}

use crate::ui::{self, Surface};
use openmt2001::{
    archive::ArchiveIndex,
    render::{PreparedScene, Renderer},
    render_scene::Scene,
    texture::TextureSet,
};
use std::{fs, path::Path};
/// Original41903d..4192df ordered runtime fills. Textured panel parts alone
/// omit these colours; the title uses the business owner's original palette.
fn retail_palette(body: u32, owner: u32) -> Vec<(&'static str, [u32; 4])> {
    let mut out = Vec::new();
    for name in [
        "BAP_BOTTOM_AREA",
        "BAP_COMMODITY_LIST",
        "BAP_COST_LIST",
        "BAP_YESTERDAY_LIST",
        "BAP_STOCK_I_HAVE_LIST",
        "BAP_TODAY_LIST",
    ] {
        out.push((name, [body; 4]));
    }
    out.push((
        "BAP_TOP_TITLE_AREA",
        [
            owner.wrapping_sub(0x01000000),
            owner.wrapping_sub(0x01000000),
            owner.wrapping_add(0x7f000000),
            owner.wrapping_add(0x7f000000),
        ],
    ));
    for name in [
        "BAP_TOPBLUE_BACKING",
        "BAP_SELLING_TYPE_AREA",
        "BAP_YESTERDAY_TYPE_AREA",
        "BAP_TODAY_TYPE_AREA",
    ] {
        out.push((name, [0xff1f3070; 4]));
    }
    for name in [
        "BAP_COMMODIDTY_TITLE",
        "BAP_COST_TITLE",
        "BAP_SELLING_TITLE",
        "BAP_YESTERDAY_TITLE",
        "BAP_STOCK_I_WANT_TITLE",
        "BAP_STOCK_I_HAVE_TITLE",
        "BAP_TODAY_TITLE",
        "BAP_TOTAL_LABEL",
        "BAP_YESTERDAY_TOTAL",
        "BAP_STOCK_I_WANT_TOTAL",
        "BAP_STOCK_I_HAVE_TOTAL",
        "BAP_TODAY_TOTAL",
    ] {
        out.push((name, [0x6d4f94b0; 4]));
    }
    for name in ["BAP_SELLING_LIST", "BAP_STOCK_I_WANT_LIST"] {
        out.push((name, [0xff202a53; 4]));
    }
    out
}
/// Original40c5ef..40c7bf, including its repeated commodity-list blend.
fn apartment_palette(body: u32, owner: u32) -> Vec<(&'static str, [u32; 4])> {
    let mut out = vec![(
        "BAP_COM_TOP_TITLE_AREA",
        [
            owner.wrapping_sub(0x01000000),
            owner.wrapping_sub(0x01000000),
            owner.wrapping_add(0x7f000000),
            owner.wrapping_add(0x7f000000),
        ],
    )];
    for name in [
        "BAP_COM_BOTTOM_AREA",
        "BAP_COM_COMMODITY_LIST",
        "BAP_COM_COMMODITY_LIST",
        "BAP_COM_TENNANTS_LIST",
        "BAP_COM_TOTALRENT_LIST",
        "BAP_COM_POTENTIALRENT_LIST",
    ] {
        out.push((name, [body; 4]));
    }
    for name in [
        "BAP_COM_TOPBLUE_BACKING",
        "BAP_COM_TENNANTS_TYPE_AREA",
        "BAP_COM_TOTALRENT_TYPE_AREA",
    ] {
        out.push((name, [0xff1f3070; 4]));
    }
    for name in [
        "BAP_COM_COMMODIDTY_TITLE",
        "BAP_COM_RENT_TITLE",
        "BAP_COM_CURRENT_TITLE",
        "BAP_COM_TOTALRENT_TITLE",
        "BAP_COM_POTENTIALRENT_TITLE",
    ] {
        out.push((name, [0x6d4f94b0; 4]));
    }
    out.push(("BAP_COM_RENT_LIST", [0xff202a53; 4]));
    out
}
fn fill_regions(
    bounds: &[(String, [f32; 4])],
    palette: Vec<(&str, [u32; 4])>,
) -> Result<Surface, String> {
    let mut fills = Surface::solid();
    for (name, colors) in palette {
        if let Some((_, rect)) = bounds.iter().find(|(n, _)| n == name) {
            fills.rect(*rect, colors);
        } else if !matches!(
            name,
            "BAP_SELLING_TYPE_AREA" | "BAP_YESTERDAY_TYPE_AREA" | "BAP_TODAY_TYPE_AREA"
        ) {
            return Err(format!("missing adjustment fill region {name}"));
        }
        // Supplied retail mesh lacks these three named selectors. Original
        //43af30/43aca0 retains its zero rectangle for an absent part (-1),
        // so these submissions have no visible area. Do not invent bounds.
    }
    Ok(fills)
}
pub struct Assets {
    base: Vec<Surface>,
    retail_bounds: Vec<(String, [f32; 4])>,
    apartment_bounds: Vec<(String, [f32; 4])>,
    body_color: u32,
    owner_colors: [u32; 10],
    apartment_base: Vec<Surface>,
    apartment_regions: Vec<[f32; 4]>,
    fonts: Vec<Surface>,
    tab: Vec<u8>,
    strings: Vec<Vec<u8>>,
    regions: Vec<[f32; 4]>,
    products: Vec<Vec<u32>>,
    buttons: Vec<Surface>,
    apply_buttons: Vec<Surface>,
    commodity_icons: Vec<Surface>,
    housing_icon: Surface,
    arrows: Vec<Surface>,
    retail_numeric: Vec<(crate::business_edit::Action, [f32; 4])>,
    apartment_numeric: Vec<(crate::business_edit::Action, [f32; 4])>,
    numeric_arrows: Vec<Surface>,
    block_names: Vec<u32>,
    // 0x417830 initializes this once for the report, not on each opening.
    remembered_row: std::cell::Cell<usize>,
    remembered_apartment_modes: std::sync::Arc<std::sync::atomic::AtomicU8>,
}
// 417830 resolves these rectangles from bap_v2.tm in 640x480 units.
// The supplied mesh's BAP_BACKING starts at x=34.56726; the cost, selling,
// yesterday, wanted, held and today titles start at 151.48628, 222.42181,
// 315.3493, 399.3493, 481.21707 and 553.90466 respectively. Keep the mesh
// origin: at 1024x768 these are x=55.3 and 242.4/355.9/504.6/639/770/886.2.
const RETAIL_FRAME: usize = 9;
const RETAIL_CAMERA: [f32; 16] = [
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
const RETAIL_HEADERS: [usize; 7] = [1421, 1470, 1471, 1472, 1473, 1474, 1475];
// The OK control's caption: language ID 0x59b ("Ok"). The retail (417830)
// and apartment (40b760) builders create it with the same style-3 button
// call and textures 0x4f..0x51.
const CONFIRM_LABEL: usize = 0x59b;
// The Apply button's caption: language ID 0x59e (pushed at 40c1d5 and 418974).
const APPLY_LABEL: usize = 0x59e;
fn retail_panel_frame(
    index: &ArchiveIndex,
    archive: &[u8],
) -> Result<(Vec<Surface>, Vec<[f32; 4]>), String> {
    ui::panel_frame_base(
        index,
        archive,
        "gamedata2/brand_new_panels/bap_v2.tm",
        &[0, 1, 2, 3, 8, 9, 10, 11, 12, 13, 14, 22, 23, 24, 25, 26, 27],
        RETAIL_FRAME,
    )
}
fn retail_header_text(
    fonts: &mut [Surface],
    tab: &[u8],
    strings: &[Vec<u8>],
    regions: &[[f32; 4]],
) -> Result<(), String> {
    for (column, id) in RETAIL_HEADERS.into_iter().enumerate() {
        let text = strings.get(id).ok_or("adjustment header language ID")?;
        // 417830 configures style 4 and applies the whole named rectangle.
        // An artificial inset narrows the held-stock title enough to wrap its last word.
        ui::text_widget_style4(fonts, tab, text, regions[8 + column], 0xffffffff)?;
    }
    Ok(())
}
fn confirm_text(
    fonts: &mut [Surface],
    tab: &[u8],
    strings: &[Vec<u8>],
    bounds: [f32; 4],
) -> Result<(), String> {
    let text = strings
        .get(CONFIRM_LABEL)
        .ok_or("adjustment confirm language ID")?;
    ui::text(
        fonts,
        tab,
        text,
        [
            bounds[0] + 2.,
            (bounds[1] + bounds[3] - 10.) * 0.5,
            bounds[2] - 2.,
            bounds[3],
        ],
        true,
        0xffffffff,
    )
}
// 0x418974/0x40c1d5 supply 85 normal, 86 hover, 87 held and 143 disabled
// through the constructors' image slots; 0x443080 selects each active state.
const APPLY_TEXTURES: [usize; 4] = [85, 86, 87, 143];
fn apply_presentation(disabled: bool, hover: bool, pressed: bool) -> (usize, u32) {
    if disabled {
        (3, 0xffffffff)
    } else if hover {
        (if pressed { 2 } else { 1 }, 0xffffffff)
    } else {
        (0, 0xffffffff)
    }
}
// Submitted terms can await the delayed command with dirty already cleared.
fn pending_terms(record: &[u8; 544]) -> bool {
    record[0x208] != 0
}
fn retail_capacity(lot: [u8; 4], height: u8, info: &[u8; 116]) -> i32 {
    openmt2001::economy::stock_capacity(
        i32::from(lot[2]) * i32::from(lot[3]),
        height,
        f32::from_le_bytes(info[0x58..0x5c].try_into().unwrap()),
    )
}
fn retail_totals(rows: &[Row], capacity: i32) -> [String; 4] {
    let (mut yesterday, mut today) = (0f32, 0f32);
    let (mut wanted, mut stock) = (0i32, 0i32);
    // 4169f0 visits products from last to first, storing each sales sum
    // as f32 before formatting the default columns as integer counts.
    for row in rows.iter().rev() {
        yesterday += f32::from(row.yesterday);
        today += f32::from(row.today);
        wanted += i32::from(row.wanted);
        stock += i32::from(row.stock);
    }
    [
        (yesterday as i32).to_string(),
        format!("{wanted}/{capacity}"),
        format!("{stock}/{capacity}"),
        (today as i32).to_string(),
    ]
}
// 416bf9/416d61/41702e/4172c3/4173b6/417495 configure every
// numeric column as style 1. 440720..440747 rounds the centered X origin;
// 416b60 uses style 0 with a twenty-unit inset for commodity names.
fn retail_row_text(
    fonts: &mut [Surface],
    tab: &[u8],
    text: &[u8],
    bounds: [f32; 4],
    column: usize,
    row: usize,
) -> Result<(), String> {
    let [left, top, right, bottom] = bounds;
    let x = if column == 0 {
        left.trunc() + 22.
    } else {
        let width = f64::from(ui::text_width(tab, text, 1.)?);
        left.trunc() + ((f64::from(right) - f64::from(left) - width) * 0.5 + 0.5).trunc() as f32
    };
    ui::text(
        fonts,
        tab,
        text,
        [x, top.trunc() + 2. + row as f32 * 17., right, bottom],
        false,
        0xffffffff,
    )
}

// 41937a..4193f2 divides the commodity list into six horizontal hit regions,
// using the full BAP_BACKING width. 4193ff..419423 paints only the hovered row.
fn retail_row_bounds(regions: &[[f32; 4]], row: usize) -> [f32; 4] {
    let backing = regions[1];
    let list = regions[15];
    let height = (f64::from(list[3]) - f64::from(list[1])) * f64::from(1.0f32 / 6.);
    [
        backing[0],
        (f64::from(list[1]) + row as f64 * height) as f32,
        backing[2],
        (f64::from(list[1]) + (row + 1) as f64 * height) as f32,
    ]
}
fn retail_row_band(regions: &[[f32; 4]], row: Option<usize>) -> Surface {
    let mut band = Surface::solid();
    if let Some(row) = row {
        band.rect(retail_row_bounds(regions, row), [0xcc37478a; 4]);
    }
    band
}
const RETAIL_ARROW_TEXTURES: [usize; 8] = [118, 119, 120, 121, 122, 123, 124, 125];
fn retail_numeric_controls(
    regions: &[(String, [f32; 4])],
) -> Result<Vec<(crate::business_edit::Action, [f32; 4])>, String> {
    use crate::business_edit::Action;
    let mut controls = Vec::with_capacity(24);
    //417fa4..4183aa resolve actual arrow parts;416440 keeps their bounds.
    for stock in [false, true] {
        let family = if stock {
            "BAP_STOCKIWANT"
        } else {
            "BAP_SELLING"
        };
        for slot in 0..6 {
            for increase in [false, true] {
                let name = format!(
                    "{family}_ROW{}_{}",
                    slot + 1,
                    if increase { "RIGHT" } else { "LEFT" }
                );
                let bounds = regions
                    .iter()
                    .find(|(n, _)| n == &name)
                    .ok_or_else(|| format!("Missing native adjustment region {name}"))?
                    .1;
                controls.push((
                    if stock {
                        Action::Stock { slot, increase }
                    } else {
                        Action::Price { slot, increase }
                    },
                    bounds,
                ));
            }
        }
    }
    Ok(controls)
}
fn apartment_numeric_controls(
    regions: &[(String, [f32; 4])],
) -> Result<Vec<(crate::business_edit::Action, [f32; 4])>, String> {
    //40bc62/40bc8e ->40af10 preserves these two original rent-arrow parts.
    [false, true]
        .into_iter()
        .map(|increase| {
            let name = if increase {
                "BAP_COM_RENT_ROW1_RIGHT"
            } else {
                "BAP_COM_RENT_ROW1_LEFT"
            };
            let bounds = regions
                .iter()
                .find(|(n, _)| n == name)
                .ok_or_else(|| format!("Missing native adjustment region {name}"))?
                .1;
            Ok((crate::business_edit::Action::Rent { increase }, bounds))
        })
        .collect()
}
/// Borrowed authoritative refresh inputs; no renderer or retained owner is consumed.
#[derive(Clone, Copy)]
pub struct RefreshScene<'a> {
    pub buildings: &'a [openmt2001::render_scene::InspectionBuilding],
    pub catalog: Option<&'a openmt2001::business_pool::BusinessCatalog>,
    pub commodities: Option<&'a [[u8; 0x1c]; 32]>,
}
impl<'a> From<&'a Scene> for RefreshScene<'a> {
    fn from(scene: &'a Scene) -> Self {
        Self {
            buildings: &scene.inspection_buildings,
            catalog: scene.saved_business_catalog.as_ref(),
            commodities: scene.saved_commodity_rows.as_ref(),
        }
    }
}
/// All fallible decoding is complete. Commit preserves the actual State's
/// channels, pending edits and control owners unless admission changed.
pub struct PreparedRefresh {
    fresh: Option<State>,
    live_building: Option<usize>,
    admission_changed: bool,
}
impl PreparedRefresh {
    pub fn commit(self, state: &mut State) {
        let Self {
            fresh,
            admission_changed,
            live_building,
        } = self;
        let Some(fresh) = fresh else {
            if let Some(building) = live_building {
                state.building = building;
            }
            return;
        };
        if admission_changed {
            state.cancel_press();
            state.edit_request = None;
            state.edit_queue.clear();
            state.edit_pending = None;
            state.edit_inflight = None;
            state.closing = false;
            state.requested_building = None;
            state.tutorial_control = None;
            state.tutorial_producer = None;
        }
        state.building = fresh.building;
        state.edit_target = fresh.edit_target;
        state.rows = fresh.rows;
        state.row_hover = state.row_hover.filter(|&row| row < state.rows.len());
        state.stock_capacity = fresh.stock_capacity;
        state.apartment = fresh.apartment;
        state.name = fresh.name;
        state.block_name = fresh.block_name;
        state.owner_color = fresh.owner_color;
        state.initialized = fresh.initialized;
        state.navigation = fresh.navigation;
        state.dirty_terms = fresh.dirty_terms || (!admission_changed && state.dirty_terms);
        state.prepared = None;
        state.dirty = true;
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickTarget {
    Button(usize),
    Edit(crate::business_edit::Action),
}
/// Most identical arrow steps sent to the worker as one request.
const EDIT_BATCH_LIMIT: u32 = 64;
pub struct State {
    input_bounds: Vec<[f32; 4]>,
    pub edit_target: Option<crate::business_edit::Target>,
    pub edit_request: Option<crate::business_edit::Action>,
    pub edit_pending: Option<std::sync::mpsc::Receiver<Result<[u8; 544], String>>>,
    pub edit_inflight: Option<crate::business_edit::Action>,
    dirty_terms: bool,
    pub activity: Option<openmt2001::business_report::activity::Stream>,
    pub activity_target: Option<crate::business_edit::Target>,
    closing: bool,
    edit_hover: Option<crate::business_edit::Action>,
    edit_pressed: Option<crate::business_edit::Action>,
    edit_repeat: ui::ButtonRepeat,
    pub ui_tick: u32,
    edit_service_tick: u32,
    edit_queue: std::collections::VecDeque<crate::business_edit::Action>,
    diagnostic: Option<String>,
    pub initialized: bool,
    pub building: usize,
    pub rows: Vec<Row>,
    stock_capacity: i32,
    row_hover: Option<usize>,
    active_row: usize,
    pub apartment: Option<Apartment>,
    pub name: u32,
    block_name: u32,
    owner_color: u32,
    pub prepared: Option<PreparedScene>,
    navigation: Vec<usize>,
    pub requested_building: Option<usize>,
    dirty: bool,
    hover: bool,
    pressed: bool,
    arrow_hover: Option<usize>,
    arrow_pressed: Option<usize>,
    tutorial_control: Option<u32>,
    tutorial_producer: Option<(u32, u32)>,
}
impl State {
    pub fn contains(&self, point: [i32; 2]) -> bool {
        self.input_bounds
            .iter()
            .any(|bounds| inside(point.map(|v| v as f32 * 0.5), *bounds))
    }
    pub fn captured(&self) -> bool {
        self.tutorial_control_pressed() || self.edit_repeat.is_active()
    }
    /// Finish queued edits before the hide callback submits the player-wide terms.
    pub fn poll_edits(
        &mut self,
        mut send: impl FnMut(
            crate::business_edit::Target,
            crate::business_edit::Action,
            u32,
            std::sync::mpsc::Sender<Result<[u8; 544], String>>,
        ) -> Result<(), String>,
    ) -> bool {
        if let Some(receiver) = &self.edit_pending {
            match receiver.try_recv() {
                Ok(result) => {
                    self.edit_pending = None;
                    if self.receive_edit(result) {
                        return true;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.edit_pending = None;
                    self.receive_edit(Err("Business session disconnected".into()));
                }
            }
        }
        if self.edit_pending.is_none()
            && let Some(target) = self.edit_target
            && let Some((action, steps)) = self.take_edit_batch()
        {
            let (reply, answer) = std::sync::mpsc::channel();
            match send(target, action, steps, reply) {
                Ok(()) => {
                    self.edit_pending = Some(answer);
                    self.edit_inflight = Some(action);
                }
                Err(error) => {
                    self.receive_edit(Err(error.to_string()));
                }
            }
        }
        false
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn input_test_fixture(apartment: bool, editable: bool) -> Self {
        let mut state = State {
            input_bounds: vec![[10., 10., 190., 310.]],
            edit_target: Some(crate::business_edit::Target {
                building: 0,
                business: 0,
            }),
            edit_request: None,
            edit_pending: None,
            edit_inflight: None,
            closing: false,
            dirty_terms: false,
            activity: None,
            activity_target: Some(crate::business_edit::Target {
                building: 0,
                business: 0,
            }),
            edit_hover: None,
            edit_pressed: None,
            edit_repeat: Default::default(),
            ui_tick: 0,
            edit_service_tick: 0,
            edit_queue: Default::default(),
            diagnostic: None,
            initialized: true,
            building: 0,
            rows: vec![],
            stock_capacity: 30,
            row_hover: None,
            active_row: 0,
            apartment: None,
            name: 0,
            block_name: 0,
            owner_color: 0,
            prepared: None,
            navigation: vec![],
            requested_building: None,
            dirty: false,
            hover: false,
            pressed: false,
            arrow_hover: None,
            arrow_pressed: None,
            tutorial_control: None,
            tutorial_producer: None,
        };
        if apartment {
            let mut record = [0; 544];
            record[..4].copy_from_slice(&1u32.to_le_bytes());
            state.apartment = Some(Apartment::from_record(&record, false, false).unwrap());
        }
        if !editable {
            state.edit_target = None;
        }
        state
    }
    /// Read the same enabled targets as mouse(), excluding report rows.
    pub fn click_target(&self) -> Option<ClickTarget> {
        if self.closing {
            return None;
        }
        self.edit_hover
            .filter(|&action| self.edit_enabled(action))
            .map(ClickTarget::Edit)
            .or_else(|| self.arrow_hover.map(|arrow| ClickTarget::Button(arrow + 1)))
            .or_else(|| self.hover.then_some(ClickTarget::Button(0)))
    }
    fn edit_enabled(&self, action: crate::business_edit::Action) -> bool {
        use crate::business_edit::Action;
        self.edit_target.is_some()
            && match action {
                Action::Price { slot, .. } | Action::Stock { slot, .. } => slot == self.active_row,
                Action::Apply => self.dirty_terms && self.edit_pending.is_none(),
                _ => true,
            }
    }
    pub fn tutorial_control_pressed(&self) -> bool {
        self.pressed || self.edit_pressed.is_some() || self.arrow_pressed.is_some()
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
    pub fn tutorial_control_at(&mut self, assets: &Assets, point: Option<[i32; 2]>) -> Option<u32> {
        self.pointer(assets, point);
        self.tutorial_hover_control()
    }
    pub fn tutorial_hover_control(&self) -> Option<u32> {
        if self.hover {
            return Some(53);
        }
        match self.edit_hover? {
            crate::business_edit::Action::Price { slot: 0, increase } => {
                Some(if increase { 41 } else { 42 })
            }
            crate::business_edit::Action::Stock { slot: 0, increase } => {
                Some(if increase { 43 } else { 44 })
            }
            // Apartment controls have separate native registrations.
            _ => None,
        }
    }
    /// Record an engine-side failure. The original panel has no status line,
    /// so it is logged rather than drawn; it also stops the live refresh.
    fn fail(&mut self, error: String) {
        eprintln!("Business adjustment: {error}");
        self.diagnostic = Some(error);
    }
    pub fn pointer(&mut self, assets: &Assets, point: Option<[i32; 2]>) {
        // 0x43c8e0/0x443350 retain the pressed action control. Re-picking a
        // commodity row here would disable its arrows and cancel the hold.
        if self.edit_repeat.is_active() {
            return;
        }
        let row = point.and_then(|p| {
            (0..self.rows.len()).rev().find(|&row| {
                let b = retail_row_bounds(&assets.regions, row);
                let [x, y] = p.map(|v| v as f32 * 0.5);
                // Original 4342c0 excludes the left and right edges.
                x > b[0] && x < b[2] && y >= b[1] && y <= b[3]
            })
        });
        if self.row_hover != row {
            self.row_hover = row;
            self.dirty = true;
        }
        // 0x418fb0 changes the enabled arrows only on a new remembered row.
        // 0x4166a0 resets the enabled row on business changes, not that memory.
        if let Some(row) = row
            && row != assets.remembered_row.get()
            && self.edit_target.is_some()
        {
            assets.remembered_row.set(row);
            self.active_row = row;
            self.edit_pressed = None;
            self.edit_repeat.cancel();
            self.dirty = true;
        }
        let edit = if self.edit_target.is_some() {
            point.and_then(|p| {
                assets
                    .edit_controls(self)
                    .into_iter()
                    .find(|(action, bounds)| {
                        self.edit_enabled(*action) && inside(p.map(|v| v as f32 * 0.5), *bounds)
                    })
                    .map(|(action, _)| action)
            })
        } else {
            None
        };
        if self.edit_hover != edit {
            self.edit_hover = edit;
            self.dirty = true;
        }
        let hit = point.is_some_and(|p| {
            inside(
                p.map(|v| v as f32 * 0.5),
                if self.apartment.is_some() {
                    assets.apartment_regions[19]
                } else {
                    assets.regions[28]
                },
            )
        });
        let arrow = point.and_then(|p| {
            if self.apartment.is_some() {
                [21, 23, 24, 26, 4, 5]
                    .iter()
                    .position(|&i| inside(p.map(|v| v as f32 * 0.5), assets.apartment_regions[i]))
            } else {
                [4, 5]
                    .iter()
                    .position(|&i| inside(p.map(|v| v as f32 * 0.5), assets.regions[i]))
                    .map(|i| i + 4)
            }
        });
        if arrow != self.arrow_hover {
            self.arrow_hover = arrow;
            self.dirty = true;
        }
        if hit != self.hover {
            self.hover = hit;
            self.dirty = true;
        }
    }
    pub fn cancel_press(&mut self) {
        self.edit_repeat.cancel();
        self.edit_pressed = None;
        self.pressed = false;
        self.arrow_pressed = None;
        self.dirty = true;
    }
    /// Stop a held arrow at release, wherever that release is routed.
    pub fn end_edit_repeat(&mut self) {
        self.edit_repeat.cancel();
    }
    pub fn mouse(&mut self, down: bool) -> bool {
        if self.closing {
            return false;
        }
        use crate::business_edit::Action;
        if down {
            if let Some(
                action @ (Action::Price { .. } | Action::Stock { .. } | Action::Rent { .. }),
            ) = self.edit_hover.filter(|&action| self.edit_enabled(action))
            {
                self.queue_edit(action);
                self.edit_repeat.press();
                self.edit_service_tick = self.ui_tick;
            }
        } else {
            self.edit_repeat.cancel();
            if self.edit_pressed == Some(Action::Apply) && self.edit_hover == Some(Action::Apply) {
                self.queue_edit(Action::Apply);
            }
        }
        self.edit_pressed = if down { self.edit_hover } else { None };
        if !down
            && self.arrow_pressed == self.arrow_hover
            && let Some(arrow) = self.arrow_hover
        {
            if arrow < 4 {
                if let Some(apartment) = &mut self.apartment {
                    apartment.toggle(arrow / 2);
                }
            } else if let Some(position) = self.navigation.iter().position(|&i| i == self.building)
            {
                self.requested_building = Some(
                    self.navigation[navigation_index(position, self.navigation.len(), arrow == 5)],
                );
            }
        }
        self.arrow_pressed = if down { self.arrow_hover } else { None };
        let close = !down && self.pressed && self.hover;
        self.pressed = down && self.hover;
        self.dirty = true;
        close && self.request_close()
    }
    pub fn request_close(&mut self) -> bool {
        // Original 43bed0 invokes hide callbacks 418f70/40c500, which
        // submit through 464060 before retail OK emits tutorial control 53.
        if self.edit_target.is_some() {
            self.closing = true;
            return false;
        }
        self.closed_tutorial_control();
        true
    }
    fn closed_tutorial_control(&mut self) {
        if self.apartment.is_none() {
            self.tutorial_control = Some(53);
        }
    }
    fn queue_edit(&mut self, action: crate::business_edit::Action) {
        if self.edit_request.is_none() {
            self.edit_request = Some(action);
        } else {
            self.edit_queue.push_back(action);
        }
        self.diagnostic = None;
    }
    /// A held arrow stays the pointer target after the pointer leaves it
    /// (0x43c8e0 with 0x443350), so it repeats until release. Consume the
    /// elapsed 50 Hz services (0x4ba580), independently of redraw frequency.
    /// One redraw replays at most `ui::HELD_CATCH_UP_TICKS`.
    pub fn service_held(&mut self) {
        let ticks = self
            .ui_tick
            .wrapping_sub(self.edit_service_tick)
            .min(ui::HELD_CATCH_UP_TICKS);
        self.edit_service_tick = self.ui_tick;
        if !self.edit_repeat.is_active() {
            return;
        }
        for _ in 0..ticks {
            self.held_update();
        }
    }
    fn held_update(&mut self) {
        if !self.closing
            && self.edit_target.is_some()
            && self
                .edit_pressed
                .is_some_and(|action| self.edit_enabled(action))
            && self.edit_repeat.held()
            && let Some(action) = self.edit_pressed
        {
            self.queue_edit(action);
        }
    }
    pub fn take_edit_request(&mut self) -> Option<crate::business_edit::Action> {
        // Finish any queued/in-flight arrow before submitting the player-wide
        // batch. A clean displayed business can still have dirty siblings.
        let action = self.edit_request.take();
        self.edit_request = self.edit_queue.pop_front();
        action.or_else(|| self.closing.then_some(crate::business_edit::Action::Apply))
    }
    /// The next request for the worker: the queued action plus the identical
    /// repeat pulses queued right behind it. One round trip per redraw would
    /// otherwise cap a held arrow at the frame rate and leave a backlog that
    /// keeps moving the value after release. Only arrows batch; every other
    /// action goes alone.
    pub fn take_edit_batch(&mut self) -> Option<(crate::business_edit::Action, u32)> {
        use crate::business_edit::Action;
        let action = self.take_edit_request()?;
        let mut steps = 1;
        if matches!(
            action,
            Action::Price { .. } | Action::Stock { .. } | Action::Rent { .. }
        ) {
            while steps < EDIT_BATCH_LIMIT && !self.closing && self.edit_request == Some(action) {
                self.take_edit_request();
                steps += 1;
            }
        }
        Some((action, steps))
    }
    pub fn receive_edit(&mut self, result: Result<[u8; 544], String>) -> bool {
        self.dirty = true;
        let action = self.edit_inflight.take();
        match result {
            Err(error) => {
                self.closing = false;
                self.fail(error);
            }
            Ok(record) => {
                // Native419d99..419da7 emits7 after all four retail edits,
                // including a price decrement clamped at0.1. Deliver it only
                // after the authoritative worker admitted the edit.
                if matches!(
                    action,
                    Some(
                        crate::business_edit::Action::Price { .. }
                            | crate::business_edit::Action::Stock { .. }
                    )
                ) {
                    self.tutorial_control = Some(7);
                    //418a3d/418bd3 register only row0's price/stock arrows.
                    //Other rows emit7 too, but have no proven registered parent.
                    let control = match action.unwrap() {
                        crate::business_edit::Action::Price { slot: 0, increase } => {
                            Some(if increase { 41 } else { 42 })
                        }
                        crate::business_edit::Action::Stock { slot: 0, increase } => {
                            Some(if increase { 43 } else { 44 })
                        }
                        _ => None,
                    };
                    self.tutorial_producer = control.map(|control| (control, 7));
                }
                // 419d99 enables Apply independently of the record's dirty
                // byte: a stock clamp can leave that byte clear. Refresh must
                // preserve the control until an explicit successful Apply.
                self.dirty_terms = match action {
                    Some(crate::business_edit::Action::Apply) => false,
                    Some(
                        crate::business_edit::Action::Price { .. }
                        | crate::business_edit::Action::Stock { .. }
                        | crate::business_edit::Action::Rent { .. },
                    ) => true,
                    _ => self.dirty_terms || pending_terms(&record),
                };
                let refreshed = if let Some(apartment) = &self.apartment {
                    apartment
                        .refresh(&record)
                        .map(|value| self.apartment = Some(value))
                } else {
                    refresh_retail_rows(&mut self.rows, &record)
                };
                if let Err(error) = refreshed {
                    self.closing = false;
                    self.fail(error);
                }
                if self.closing && action == Some(crate::business_edit::Action::Apply) {
                    self.closed_tutorial_control();
                    return true;
                }
            }
        }
        false
    }
    pub fn poll_activity(&mut self) -> Result<bool, String> {
        while let Some(update) = self
            .activity
            .as_ref()
            .and_then(|stream| stream.updates.try_recv().ok())
        {
            match update? {
                Some(sample) => self.receive_activity(sample)?,
                None => return Ok(true),
            }
        }
        Ok(false)
    }
    /// Apply a timer sample without replacing input, channel or toggle owners.
    /// B4166a0/4169f0 rebuild labels, rows and totals; H40b1d0 rebuilds rent,
    /// capacity, tenant and income history according to the retained toggles.
    pub fn receive_activity(
        &mut self,
        sample: openmt2001::business_report::activity::Sample,
    ) -> Result<(), String> {
        let record = &sample.record;
        let kind = u32::from_le_bytes(record[4..8].try_into().unwrap()) as usize;
        if let Some(apartment) = &self.apartment {
            self.apartment = Some(apartment.refresh(record)?);
        } else {
            self.rows = rows(
                record,
                &sample.catalog,
                &sample.commodities,
                &sample.products,
            )?;
            self.stock_capacity = sample.capacity;
        }
        if self.apartment.is_none() {
            self.name = u32::from_le_bytes(
                sample
                    .catalog
                    .row(kind)
                    .ok_or("Activity report catalog missing")?[8..12]
                    .try_into()
                    .unwrap(),
            );
        }
        // 4166a0(false) and 40b1d0 preserve the controls and owner palette
        // installed on show; a sale alone does not hide or re-admit the panel.
        if let Some(target) = &mut self.edit_target {
            target.business = sample.business;
        }
        self.dirty_terms |= pending_terms(record);
        self.row_hover = self.row_hover.filter(|&row| row < self.rows.len());
        self.dirty = true;
        Ok(())
    }
    pub fn prepare(&mut self, assets: &Assets, renderer: &Renderer) -> Result<(), String> {
        if self.dirty || self.prepared.is_none() {
            self.prepared = Some(assets.prepare(renderer, self)?);
            self.dirty = false;
        }
        Ok(())
    }
}
fn refresh_retail_rows(rows: &mut [Row], record: &[u8; 544]) -> Result<(), String> {
    if record[..4] != [0; 4] || rows.len() > 6 {
        return Err("retail adjustment refresh changed business class".into());
    }
    let bank = usize::from(record[0x209]);
    if bank >= 4 {
        return Err("adjustment sales history bank".into());
    }
    let short = |at| u16::from_le_bytes(record[at..at + 2].try_into().unwrap());
    let mut updated = rows.to_vec();
    for (slot, row) in updated.iter_mut().enumerate() {
        row.price = f32::from_le_bytes(
            record[0x1ec + slot * 4..0x1f0 + slot * 4]
                .try_into()
                .unwrap(),
        );
        if !row.price.is_finite() {
            return Err("nonfinite adjustment refresh price".into());
        }
        let stock = 0x80 + slot * 0x34;
        row.yesterday = short(stock + 2 + ((bank + 3) & 3) * 2);
        row.wanted = short(0x1e0 + slot * 2) as i16;
        row.stock = short(stock);
        row.today = short(stock + 2 + bank * 2);
    }
    rows.clone_from_slice(&updated);
    Ok(())
}
fn navigation_index(current: usize, count: usize, next: bool) -> usize {
    if next {
        (current + 1) % count
    } else {
        (current + count - 1) % count
    }
}
fn business_order<'a>(
    records: impl Iterator<Item = (usize, &'a [u8; 544])>,
    owner: u8,
    kind: u8,
) -> Vec<usize> {
    let mut result: Vec<_> = records
        .filter(|(_, r)| r[..4] == [kind, 0, 0, 0] && r[0x21c] != 0 && r[0xa] == owner)
        .map(|(slot, _)| slot)
        .collect();
    result.sort_unstable_by(|a, b| b.cmp(a));
    result
}
fn inspection_record(
    building: &openmt2001::render_scene::InspectionBuilding,
) -> Option<(usize, &[u8; 544])> {
    building
        .business()
        .map(|b| (b.slot, &b.record))
        .or_else(|| {
            building
                .initialized_apartment
                .as_ref()
                .map(|b| (b.slot, &b.record))
        })
}
fn business_navigation(scene: RefreshScene<'_>, owner: u8, kind: u8) -> Vec<usize> {
    let records = scene.buildings.iter().filter_map(inspection_record);
    business_order(records, owner, kind)
        .iter()
        .map(|slot| {
            scene
                .buildings
                .iter()
                .position(|b| inspection_record(b).is_some_and(|(id, _)| id == *slot))
                .unwrap()
        })
        .collect()
}
fn inside(p: [f32; 2], b: [f32; 4]) -> bool {
    p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3]
}
impl Assets {
    pub fn apply_board(
        &mut self,
        board: &openmt2001::packed_language::PackedLanguage,
    ) -> Result<(), String> {
        crate::board_selection::overlay(&mut self.strings, board)
    }

    /// Runtime editing uses the same native one-based owner byte as the worker.
    /// A missing current player keeps inspection available without mutation.
    pub fn open_for_owner(
        &self,
        scene: &Scene,
        building: usize,
        owner: Option<u8>,
    ) -> Result<Option<State>, String> {
        self.open_for_owner_view(scene.into(), building, owner)
    }
    pub fn open_for_owner_view(
        &self,
        scene: RefreshScene<'_>,
        building: usize,
        owner: Option<u8>,
    ) -> Result<Option<State>, String> {
        let mut state = self.open_view(scene, building)?;
        if let Some(state) = &mut state {
            let editable = scene
                .buildings
                .get(building)
                .and_then(inspection_record)
                .is_some_and(|(_, record)| owner == Some(record[10]));
            if !editable {
                state.edit_target = None;
                state.edit_request = None;
                state.edit_queue.clear();
            }
        }
        Ok(state)
    }
    /// Preserve a displayed business across a structural scene refresh. Native
    /// pool identity, rather than the scene vector index, owns the panel.
    pub fn refresh(
        &self,
        scene: &Scene,
        previous: &Scene,
        state: &mut State,
        owner: Option<u8>,
    ) -> Result<bool, String> {
        let prepared =
            self.prepare_refresh(scene.into(), &previous.inspection_buildings, state, owner)?;
        if let Some(prepared) = prepared {
            prepared.commit(state);
            Ok(true)
        } else {
            Ok(false)
        }
    }
    pub fn prepare_refresh(
        &self,
        scene: RefreshScene<'_>,
        previous: &[openmt2001::render_scene::InspectionBuilding],
        state: &State,
        owner: Option<u8>,
    ) -> Result<Option<PreparedRefresh>, String> {
        // Live B/H values and validity belong to message11, not scene polls.
        // A structural refresh may only remap the scene index between ticks.
        if let Some(stream) = &state.activity {
            return Ok(Some(PreparedRefresh {
                fresh: None,
                live_building: scene
                    .buildings
                    .iter()
                    .position(|b| b.runtime_slot == Some(stream.building)),
                admission_changed: false,
            }));
        }
        let Some(old) = previous.get(state.building) else {
            return Ok(None);
        };
        let Some((business, old_record)) = inspection_record(old) else {
            return Ok(None);
        };
        let Some(building) = scene.buildings.iter().position(|candidate| {
            let same_building = if let Some(slot) = old.runtime_slot {
                candidate.runtime_slot == Some(slot)
            } else if let Some(slot) = old.saved_slot {
                candidate.saved_slot == Some(slot)
            } else {
                false
            };
            same_building && inspection_record(candidate).is_some_and(|(slot, _)| slot == business)
        }) else {
            return Ok(None);
        };
        let Some(mut fresh) = self.open_for_owner_view(scene, building, owner)? else {
            return Ok(None);
        };
        let new_record = inspection_record(&scene.buildings[building]).unwrap().1;
        let admission_changed = old_record[..8] != new_record[..8]
            || old_record[10] != new_record[10]
            || state.edit_target.is_some() != fresh.edit_target.is_some();
        if let (Some(old), Some(new)) = (&state.apartment, &mut fresh.apartment) {
            *new = old.refresh(new_record)?;
        }
        Ok(Some(PreparedRefresh {
            fresh: Some(fresh),
            live_building: None,
            admission_changed,
        }))
    }
    fn edit_controls(&self, state: &State) -> Vec<(crate::business_edit::Action, [f32; 4])> {
        use crate::business_edit::Action;
        let mut controls = Vec::new();
        if state.apartment.is_some() {
            controls.extend(self.apartment_numeric.iter().copied());
            controls.push((Action::Apply, self.apartment_regions[20]));
        } else {
            controls.extend(self.retail_numeric.iter().copied().filter(|(action, _)| {
                let (Action::Price { slot, .. } | Action::Stock { slot, .. }) = *action else {
                    unreachable!()
                };
                slot < state.rows.len()
            }));
            controls.push((Action::Apply, self.regions[29]));
        }
        controls
    }
    fn prepare_edits(
        &self,
        state: &State,
        surfaces: &mut Vec<Surface>,
        fonts: &mut [Surface],
    ) -> Result<(), String> {
        use crate::business_edit::Action;
        if state.edit_target.is_none() && state.apartment.is_some() {
            return Ok(());
        }
        for (action, b) in self.edit_controls(state) {
            let disabled = !state.edit_enabled(action);
            let phase = if state.edit_hover == Some(action) && !disabled {
                if state.edit_pressed == Some(action) {
                    2
                } else {
                    1
                }
            } else {
                0
            };
            let apply = apply_presentation(
                disabled,
                state.edit_hover == Some(action),
                state.edit_pressed == Some(action),
            );
            let mut icon = match action {
                Action::Apply => self.apply_buttons[apply.0].clone(),
                Action::Price { increase, .. }
                | Action::Stock { increase, .. }
                | Action::Rent { increase } => self.numeric_arrows
                    [usize::from(increase) * 4 + if disabled { 3 } else { phase }]
                .clone(),
                Action::Refresh => unreachable!(),
            };
            icon.quad(
                [[b[0], b[1]], [b[0], b[3]], [b[2], b[3]], [b[2], b[1]]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [0xffffffff; 4],
            );
            surfaces.push(icon);
            if action == Action::Apply {
                let label = self
                    .strings
                    .get(APPLY_LABEL)
                    .ok_or("adjustment apply language ID")?;
                ui::text(
                    fonts,
                    &self.tab,
                    label,
                    [b[0], b[1] + 7., b[2], b[3]],
                    true,
                    apply.1,
                )?;
            }
        }
        Ok(())
    }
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
        let (base, regions) = retail_panel_frame(index, archive)?;
        let (apartment_base, apartment_regions) = ui::panel_frame_base(
            index,
            archive,
            "gamedata2/brand_new_panels/bap_apartments_v2.tm",
            &[0, 1, 2, 3, 8, 9, 10, 11, 12, 18],
            0,
        )?;
        let payload = |name: &str| -> Result<&[u8], String> {
            let e = index
                .find(name)
                .ok_or("Business Adjustment asset missing")?;
            archive
                .get(e.offset as usize..(e.offset + e.length) as usize)
                .ok_or("Business Adjustment asset range".into())
        };
        let mesh =
            openmt2001::mesh::CachedMesh::parse(payload("gamedata2/brand_new_panels/bap_v2.tm")?)?;
        let retail_bounds: Vec<_> = openmt2001::ui_mesh::regions(&mesh, RETAIL_FRAME)?
            .into_iter()
            .map(|r| (r.name, r.bounds))
            .collect();
        let retail_numeric = retail_numeric_controls(&retail_bounds)?;
        let mesh = openmt2001::mesh::CachedMesh::parse(payload(
            "gamedata2/brand_new_panels/bap_apartments_v2.tm",
        )?)?;
        let apartment_bounds: Vec<_> = openmt2001::ui_mesh::regions(&mesh, 0)?
            .into_iter()
            .map(|r| (r.name, r.bounds))
            .collect();
        let apartment_numeric = apartment_numeric_controls(&apartment_bounds)?;
        let fonts = TextureSet::parse(payload("gamedata2/font640/textures.gtd")?)
            .map_err(|e| e.to_string())?
            .textures[6..8]
            .iter()
            .map(Surface::from_cached_texture)
            .collect();
        let buttons = TextureSet::parse(payload("gamedata2/GenericTextures640/textures.gtd")?)
            .map_err(|e| e.to_string())?
            .textures[79..82]
            .iter()
            .map(Surface::from_cached_texture)
            .collect();
        let generic = TextureSet::parse(payload("gamedata2/GenericTextures640/textures.gtd")?)
            .map_err(|e| e.to_string())?;
        // 40c83e..40c851 draws global 68aedc, ordinal 45 in the
        // generic texture bank registered at 68ae28 by 4c0f9f.
        let housing_icon = Surface::from_cached_texture(&generic.textures[45]);
        let apply_buttons = APPLY_TEXTURES
            .iter()
            .map(|&i| Surface::from_cached_texture(&generic.textures[i]))
            .collect();
        let arrows = [97, 98, 99, 101, 102, 103]
            .iter()
            .map(|&i| Surface::from_cached_texture(&generic.textures[i]))
            .collect();
        let numeric_arrows = RETAIL_ARROW_TEXTURES
            .iter()
            .map(|&i| Surface::from_cached_texture(&generic.textures[i]))
            .collect();
        let tab = fs::read(installer.content_join("Standard/fonts/tahoma10bldnoantip.tab"))
            .map_err(|e| e.to_string())?;
        let body_color = image
            .game_data()?
            .get(openmt2001::game_data::front_end::PANEL_COLORS)
            .map_err(|error| error.to_string())?
            .body();
        let owner_colors = image
            .game_data()?
            .get(openmt2001::game_data::front_end::CHARACTER_RECORDS)
            .map_err(|error| error.to_string())?
            .rows
            .map(|row| row.color);
        let block_names = openmt2001::board::Board::from_v14(image)?
            .blocks
            .iter()
            .map(|b| b.text_id)
            .collect();
        let mut commodity = openmt2001::commodity_script::State::from_v14(image, [0; 5])?;
        let mut state = openmt2001::business_script::State::from_v14(image)?;
        let mut runtime = openmt2001::lua4::Runtime::new()?;
        let business = openmt2001::business_script::Bindings::register(&mut runtime, image, 100)?;
        let commodities =
            openmt2001::commodity_script::Bindings::register(&mut runtime, image, 200)?;
        runtime.execute(
            "Business Adjustment default commodity catalog",
            &fs::read(installer.content_join("scripts/DEFAULT/commoditysettings.lua"))
                .map_err(|e| e.to_string())?,
            &mut |id, args| commodities.handle(id, args, &mut commodity),
        )?;
        runtime.execute(
            "Business Adjustment default product order",
            &fs::read(installer.content_join("scripts/DEFAULT/businesssettings.lua"))
                .map_err(|e| e.to_string())?,
            &mut |id, args| business.handle(id, args, &mut state, &commodity),
        )?;
        let products = state
            .products
            .iter()
            .enumerate()
            .map(|(i, slots)| {
                slots[..usize::from(state.info.rows()[i][0x4c])]
                    .iter()
                    .map(|p| p[0])
                    .collect()
            })
            .collect();
        let commodity_icons = commodity
            .rows
            .iter()
            .map(|row| {
                let image = u32::from_le_bytes(row[12..16].try_into().unwrap()) as usize;
                generic
                    .textures
                    .get(image)
                    .map(Surface::from_cached_texture)
                    .ok_or("adjustment commodity icon texture".to_string())
            })
            .collect::<Result<Vec<_>, _>>()?;
        let strings = crate::tooltip::localized_strings(installer, strings)?;
        Ok(Self {
            base,
            retail_bounds,
            apartment_bounds,
            body_color,
            owner_colors,
            apartment_base,
            apartment_regions,
            fonts,
            tab,
            strings,
            regions,
            products,
            buttons,
            apply_buttons,
            commodity_icons,
            housing_icon,
            arrows,
            retail_numeric,
            apartment_numeric,
            numeric_arrows,
            block_names,
            remembered_row: Default::default(),
            remembered_apartment_modes: Default::default(),
        })
    }
    pub fn open(&self, scene: &Scene, building: usize) -> Result<Option<State>, String> {
        self.open_view(scene.into(), building)
    }
    fn open_view(&self, scene: RefreshScene<'_>, building: usize) -> Result<Option<State>, String> {
        let b = scene
            .buildings
            .get(building)
            .ok_or("adjustment building index")?;
        let Some((_, record)) = inspection_record(b) else {
            return Ok(None);
        };
        let edit_target = b.runtime_slot.map(|building| crate::business_edit::Target {
            building,
            business: inspection_record(b).unwrap().0,
        });
        let proprietor_character = b
            .business()
            .and_then(|business| business.owner_character)
            .or_else(|| {
                b.initialized_apartment
                    .as_ref()
                    .and_then(|business| business.owner_character)
            });
        let owner_color = match proprietor_character {
            Some(c) => *self
                .owner_colors
                .get(c as usize)
                .ok_or("adjustment owner character")?,
            None => 0x00909090,
        };
        if record[..4] == [1, 0, 0, 0] {
            return Ok(Some(State {
                input_bounds: self.apartment_regions.clone(),
                edit_target,
                edit_request: edit_target.map(|_| crate::business_edit::Action::Refresh),
                edit_pending: None,
                edit_inflight: None,
                closing: false,
                dirty_terms: pending_terms(record),
                activity: None,
                activity_target: edit_target,
                edit_hover: None,
                edit_pressed: None,
                edit_repeat: Default::default(),
                ui_tick: 0,
                edit_service_tick: 0,
                edit_queue: Default::default(),
                diagnostic: None,
                initialized: b.initialized_apartment.is_some(),
                building,
                rows: vec![],
                stock_capacity: 0,
                row_hover: None,
                active_row: 0,
                apartment: Some({
                    let modes = self
                        .remembered_apartment_modes
                        .load(std::sync::atomic::Ordering::Relaxed);
                    let mut apartment =
                        Apartment::from_record(record, modes & 1 != 0, modes & 2 != 0)?;
                    apartment.remembered_modes = Some(self.remembered_apartment_modes.clone());
                    apartment
                }),
                name: b
                    .business()
                    .map(|b| b.name_text_id)
                    .or_else(|| b.initialized_apartment.as_ref().map(|b| b.name_text_id))
                    .ok_or("apartment name missing")?,
                block_name: self.block_names[b.category],
                owner_color,
                prepared: None,
                navigation: business_navigation(scene, record[0xa], 1),
                requested_building: None,
                dirty: true,
                hover: false,
                pressed: false,
                arrow_hover: None,
                arrow_pressed: None,
                tutorial_control: None,
                tutorial_producer: None,
            }));
        }
        let business = b
            .business()
            .ok_or("initialized non-apartment adjustment unsupported")?;
        if business.record[..4] != [0, 0, 0, 0] {
            return Ok(None);
        }
        let info = scene.catalog.ok_or("saved BusinessInfo missing")?;
        let commodities = scene.commodities.ok_or("saved commodities missing")?;
        let products = self
            .products
            .get(business.business_type as usize)
            .ok_or("business product order missing")?;
        Ok(Some(State {
            input_bounds: self.regions.clone(),
            edit_target,
            edit_request: edit_target.map(|_| crate::business_edit::Action::Refresh),
            edit_pending: None,
            edit_inflight: None,
            closing: false,
            dirty_terms: pending_terms(record),
            activity: None,
            activity_target: edit_target,
            edit_hover: None,
            edit_pressed: None,
            edit_repeat: Default::default(),
            ui_tick: 0,
            edit_service_tick: 0,
            edit_queue: Default::default(),
            diagnostic: None,
            initialized: b.runtime_slot.is_some(),
            building,
            rows: rows(&business.record, info, commodities, products)?,
            stock_capacity: retail_capacity(
                b.lot,
                b.height,
                info.row(business.business_type as usize)
                    .ok_or("adjustment business kind")?,
            ),
            row_hover: None,
            active_row: 0,
            apartment: None,
            name: business.name_text_id,
            block_name: self.block_names[b.category],
            owner_color,
            prepared: None,
            navigation: business_navigation(scene, business.record[0xa], 0),
            requested_building: None,
            dirty: true,
            hover: false,
            pressed: false,
            arrow_hover: None,
            arrow_pressed: None,
            tutorial_control: None,
            tutorial_producer: None,
        }))
    }
    pub fn navigate(&self, scene: &Scene, state: &State, building: usize) -> Result<State, String> {
        self.navigate_view(scene.into(), state, building)
    }
    fn navigate_view(
        &self,
        scene: RefreshScene<'_>,
        state: &State,
        building: usize,
    ) -> Result<State, String> {
        if !state.navigation.contains(&building) {
            return Err("adjustment navigation target outside original list".into());
        }
        let mut next = self
            .open_view(scene, building)?
            .ok_or("adjustment navigation target missing")?;
        if state.edit_target.is_none() {
            next.edit_target = None;
            next.edit_request = None;
        }
        if let (Some(previous), Some(apartment)) = (&state.apartment, &mut next.apartment) {
            let record = inspection_record(&scene.buildings[building]).unwrap().1;
            *apartment = previous.refresh(record)?;
        }
        Ok(next)
    }
    fn prepare_commodity_icons(
        &self,
        rows: &[Row],
        surfaces: &mut Vec<Surface>,
    ) -> Result<(), String> {
        for (slot, row) in rows.iter().enumerate() {
            let name = format!("BAP_COMM_ICON_ROW{}", slot + 1);
            let b = self
                .retail_bounds
                .iter()
                .find(|(n, _)| n == &name)
                .ok_or_else(|| format!("missing adjustment icon region {name}"))?
                .1;
            let mut icon = self
                .commodity_icons
                .get(row.commodity as usize)
                .ok_or("adjustment commodity icon identity")?
                .clone();
            icon.quad(
                [[b[0], b[1]], [b[0], b[3]], [b[2], b[3]], [b[2], b[1]]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [0xffffffff; 4],
            );
            surfaces.push(icon);
        }
        Ok(())
    }
    fn prepare(&self, renderer: &Renderer, state: &State) -> Result<PreparedScene, String> {
        if let Some(apartment) = &state.apartment {
            return self.prepare_apartment(renderer, state, apartment);
        }
        let mut surfaces = self.base.clone();
        surfaces.push(fill_regions(
            &self.retail_bounds,
            retail_palette(self.body_color, state.owner_color),
        )?);
        let mut fonts = self.fonts.clone();
        let label = |id: u32| {
            self.strings
                .get(id as usize)
                .map(Vec::as_slice)
                .ok_or("adjustment language ID")
        };
        let mut title = label(state.name)?.to_vec();
        title.extend_from_slice(&[b':' - 32, 0]);
        title.extend_from_slice(label(state.block_name)?);
        ui::text_fit(
            &mut fonts,
            &self.tab,
            &title,
            self.regions[6],
            false,
            0xffffffff,
        )?;
        for (i, region) in [4, 5].into_iter().enumerate() {
            let state_index = if state.arrow_hover == Some(i + 4) {
                if state.arrow_pressed == Some(i + 4) {
                    2
                } else {
                    1
                }
            } else {
                0
            };
            let mut arrow = self.arrows[i * 3 + state_index].clone();
            let b = self.regions[region];
            arrow.quad(
                [[b[0], b[1]], [b[0], b[3]], [b[2], b[3]], [b[2], b[1]]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [0xffffffff; 4],
            );
            surfaces.push(arrow);
        }
        retail_header_text(&mut fonts, &self.tab, &self.strings, &self.regions)?;
        let currency = label(2243)?;
        let currency_suffix = label(2244)?.first() != Some(&0x4c);
        surfaces.push(retail_row_band(&self.regions, state.row_hover));
        self.prepare_commodity_icons(&state.rows, &mut surfaces)?;
        for (row, item) in state.rows.iter().enumerate() {
            let numbers = [
                Vec::new(),
                ui::formatted_float_money(item.cost, currency, currency_suffix)?,
                ui::formatted_float_money(item.price, currency, currency_suffix)?,
                item.yesterday.to_string().bytes().map(|b| b - 32).collect(),
                item.wanted.to_string().bytes().map(|b| b - 32).collect(),
                item.stock.to_string().bytes().map(|b| b - 32).collect(),
                item.today.to_string().bytes().map(|b| b - 32).collect(),
            ];
            for (column, text) in numbers.iter().enumerate() {
                let encoded = if column == 0 {
                    label(item.name)?
                } else {
                    text.as_slice()
                };
                retail_row_text(
                    &mut fonts,
                    &self.tab,
                    encoded,
                    self.regions[15 + column],
                    column,
                    row,
                )?;
            }
        }
        let b = self.regions[22];
        ui::text(
            &mut fonts,
            &self.tab,
            label(1476)?,
            [b[0] + 2., (b[1] + b[3] - 10.) * 0.5, b[2] - 2., b[3]],
            false,
            0xffffffff,
        )?;
        for (i, total) in retail_totals(&state.rows, state.stock_capacity)
            .into_iter()
            .enumerate()
        {
            // 417545/4175b9/4176a9/41775d use centered style 4 totals.
            ui::text_widget_style4(
                &mut fonts,
                &self.tab,
                &total.bytes().map(|b| b - 32).collect::<Vec<_>>(),
                self.regions[23 + i],
                0xffffffff,
            )?;
        }
        let mut button = self.buttons[if state.pressed && state.hover {
            2
        } else if state.hover {
            1
        } else {
            0
        }]
        .clone();
        let b = self.regions[28];
        button.quad(
            [[b[0], b[1]], [b[0], b[3]], [b[2], b[3]], [b[2], b[1]]],
            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            [0xffffffff; 4],
        );
        surfaces.push(button);
        confirm_text(&mut fonts, &self.tab, &self.strings, b)?;
        self.prepare_edits(state, &mut surfaces, &mut fonts)?;
        surfaces.extend(fonts);
        renderer.prepare(
            &surfaces.iter().map(Surface::draw).collect::<Vec<_>>(),
            RETAIL_CAMERA,
            None,
        )
    }
}

/// Four values emitted by original 40b1d0. Modes select retained record history.
#[derive(Debug, Clone)]
pub struct Apartment {
    pub rent: f32,
    pub tenants: u16,
    pub capacity: u16,
    pub total_rent: f32,
    pub potential_rent: i32,
    modes: [bool; 2],
    remembered_modes: Option<std::sync::Arc<std::sync::atomic::AtomicU8>>,
    tenant_history: [u16; 2],
    rent_history: [f32; 2],
}
impl Apartment {
    fn toggle(&mut self, column: usize) {
        self.modes[column] = !self.modes[column];
        if let Some(remembered) = &self.remembered_modes {
            remembered.store(
                u8::from(self.modes[0]) | (u8::from(self.modes[1]) << 1),
                std::sync::atomic::Ordering::Relaxed,
            );
        }
        self.tenants = self.tenant_history[usize::from(self.modes[0])];
        self.total_rent = self.rent_history[usize::from(self.modes[1])];
    }
    fn refresh(&self, record: &[u8; 544]) -> Result<Self, String> {
        let mut apartment = Self::from_record(record, self.modes[0], self.modes[1])?;
        apartment.remembered_modes = self.remembered_modes.clone();
        Ok(apartment)
    }
    pub fn from_record(
        record: &[u8; 544],
        previous_tenants: bool,
        previous_income: bool,
    ) -> Result<Self, String> {
        let f = |at| f32::from_le_bytes(record[at..at + 4].try_into().unwrap());
        let u = |at| u16::from_le_bytes(record[at..at + 2].try_into().unwrap());
        if record[..4] != [1, 0, 0, 0] {
            return Err("apartment adjustment requires housing".into());
        }
        let rent = f(0x204);
        let total_rent = f(if previous_income { 0x14 } else { 0x50 });
        if !rent.is_finite() || !f(0x14).is_finite() || !f(0x50).is_finite() {
            return Err("nonfinite apartment display value".into());
        }
        let capacity = u(0xe);
        // 40b1d0 keeps FLD f32 rent * zero-extended u16 capacity on x87.
        // The product is exact in f64 (at most 40 significant bits). 50e928
        // truncates to i64, then only its low signed 32 bits reach integer money.
        // Invalid conversions (nonfinite or outside i64) yield 0x8000000000000000,
        // whose low word is zero. Nonfinite rent is rejected above for float money.
        let potential = openmt2001::x87::Sum::from_f64(f64::from(rent) * f64::from(capacity))
            .map_or(0, |value| value.ftol_low_word());
        Ok(Self {
            rent,
            tenants: u(if previous_tenants { 0x12 } else { 0x10 }),
            capacity,
            total_rent,
            potential_rent: potential,
            modes: [previous_tenants, previous_income],
            remembered_modes: None,
            tenant_history: [u(0x10), u(0x12)],
            rent_history: [f(0x50), f(0x14)],
        })
    }
}
impl Assets {
    fn apartment_row(
        &self,
        fonts: &mut [Surface],
        surfaces: &mut Vec<Surface>,
        apartment: &Apartment,
    ) -> Result<(), String> {
        let label = |id: usize| {
            self.strings
                .get(id)
                .map(Vec::as_slice)
                .ok_or("apartment language ID")
        };
        let symbol = label(2243)?;
        let suffix = label(2244)?.first() != Some(&0x4c);
        let values = [
            (13, label(1427)?.to_vec()),
            (
                14,
                ui::formatted_float_money(apartment.rent, symbol, suffix)?,
            ),
            (
                15,
                format!("{}/{}", apartment.tenants, apartment.capacity)
                    .bytes()
                    .map(|b| b - 32)
                    .collect(),
            ),
            (
                16,
                ui::formatted_float_money(apartment.total_rent, symbol, suffix)?,
            ),
            (
                17,
                ui::integer_money(apartment.potential_rent, symbol, suffix),
            ),
        ];
        // 40bef2..40c06f select style 4 for Housing and all four values.
        // 40b1d0 retains that style on refresh, including either history mode.
        // Use the entire mesh region, independent of rent-edit admission.
        for (region, value) in values {
            ui::text_widget_style4(
                fonts,
                &self.tab,
                &value,
                self.apartment_regions[region],
                0xffffffff,
            )?;
        }
        let b = self
            .apartment_bounds
            .iter()
            .find(|(name, _)| name == "BAP_COM_COMM_ICON_ROW1")
            .ok_or("missing apartment housing icon region")?
            .1;
        let mut icon = self.housing_icon.clone();
        icon.quad(
            [[b[0], b[1]], [b[0], b[3]], [b[2], b[3]], [b[2], b[1]]],
            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            [0xffffffff; 4],
        );
        surfaces.push(icon);
        Ok(())
    }

    fn prepare_apartment(
        &self,
        renderer: &Renderer,
        state: &State,
        apartment: &Apartment,
    ) -> Result<PreparedScene, String> {
        let mut surfaces = self.apartment_base.clone();
        surfaces.push(fill_regions(
            &self.apartment_bounds,
            apartment_palette(self.body_color, state.owner_color),
        )?);
        let mut fonts = self.fonts.clone();
        let label = |id: usize| {
            self.strings
                .get(id)
                .map(Vec::as_slice)
                .ok_or("apartment language ID")
        };
        let regions = &self.apartment_regions;
        let mut title = label(state.name as usize)?.to_vec();
        title.extend_from_slice(&[0, b'-' - 32, 0]);
        title.extend_from_slice(label(state.block_name as usize)?);
        ui::text_fit(&mut fonts, &self.tab, &title, regions[6], false, 0xffffffff)?;
        for (region, id) in [(8, 1421), (9, 1423), (10, 1424), (11, 1425), (12, 1426)] {
            let b = regions[region];
            ui::text(
                &mut fonts,
                &self.tab,
                label(id)?,
                [b[0] + 2., b[1] + 2., b[2] - 2., b[3]],
                true,
                0xffffffff,
            )?;
        }
        for (column, region) in [22, 25].into_iter().enumerate() {
            ui::text(
                &mut fonts,
                &self.tab,
                label(if apartment.modes[column] { 32 } else { 33 })?,
                regions[region],
                true,
                0xffffffff,
            )?;
        }
        self.apartment_row(&mut fonts, &mut surfaces, apartment)?;
        for (i, region) in [21, 23, 24, 26, 4, 5].into_iter().enumerate() {
            let state_index = if state.arrow_hover == Some(i) {
                if state.arrow_pressed == Some(i) { 2 } else { 1 }
            } else {
                0
            };
            let mut arrow = self.arrows[(i % 2) * 3 + state_index].clone();
            let b = regions[region];
            arrow.quad(
                [[b[0], b[1]], [b[0], b[3]], [b[2], b[3]], [b[2], b[1]]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [0xffffffff; 4],
            );
            surfaces.push(arrow);
        }
        let b = regions[19];
        let mut button = self.buttons[if state.pressed && state.hover {
            2
        } else if state.hover {
            1
        } else {
            0
        }]
        .clone();
        button.quad(
            [[b[0], b[1]], [b[0], b[3]], [b[2], b[3]], [b[2], b[1]]],
            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            [0xffffffff; 4],
        );
        surfaces.push(button);
        confirm_text(&mut fonts, &self.tab, &self.strings, b)?;
        self.prepare_edits(state, &mut surfaces, &mut fonts)?;
        surfaces.extend(fonts);
        renderer.prepare(
            &surfaces.iter().map(Surface::draw).collect::<Vec<_>>(),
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
                -1.,
                1.,
                0.,
                1.,
            ],
            None,
        )
    }
}

#[cfg(any(test, feature = "test-support"))]
pub fn verify_live_panels(scene: &Scene) {
    let read = |name| fs::read(openmt2001::fixtures::path(name)).unwrap();
    let executable = read("OPENMT2001_EXE");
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
            let text = &bytes[at..end];
            at = end;
            text
        })
        .collect::<Vec<_>>();
    let assets = Assets::load(&index, &archive, installer, &strings, &executable).unwrap();
    for (_name, index) in [
        (
            "apartment",
            scene
                .inspection_buildings
                .iter()
                .position(|b| b.initialized_apartment.is_some()),
        ),
        (
            "retail",
            scene
                .inspection_buildings
                .iter()
                .position(|b| b.initialized_business.is_some()),
        ),
    ] {
        let Some(index) = index else {
            continue;
        };
        let mut state = assets.open(scene, index).unwrap().unwrap();
        // Scenario11's original card73 can transfer business+0xa owner1 to
        // owner4 while category0 land remains owner1. Keep their title palettes
        // distinct on first open and after the retained panel refresh.
        let mut transferred = scene.clone();
        let selected = &mut transferred.inspection_buildings[index];
        selected.saved_owner_character = Some(0);
        if let Some(apartment) = &mut selected.initialized_apartment {
            apartment.record[0xa] = 4;
            apartment.owner_character = Some(3);
        } else if let Some(business) = &mut selected.initialized_business {
            business.record[0xa] = 4;
            business.owner_character = Some(3);
        }
        let opened = assets.open(&transferred, index).unwrap().unwrap();
        assert_eq!(opened.owner_color, assets.owner_colors[3]);
        assert_ne!(opened.owner_color, assets.owner_colors[0]);
        let mut retained = assets.open(scene, index).unwrap().unwrap();
        assert!(
            assets
                .refresh(&transferred, scene, &mut retained, None)
                .unwrap()
        );
        assert_eq!(retained.owner_color, assets.owner_colors[3]);
        let mut unowned = transferred.clone();
        let selected = &mut unowned.inspection_buildings[index];
        if let Some(apartment) = &mut selected.initialized_apartment {
            apartment.record[0xa] = 0;
            apartment.owner_character = None;
        } else if let Some(business) = &mut selected.initialized_business {
            business.record[0xa] = 0;
            business.owner_character = None;
        }
        assert_eq!(
            assets.open(&unowned, index).unwrap().unwrap().owner_color,
            0x00909090
        );
        assert_eq!(
            state.edit_request.take(),
            Some(crate::business_edit::Action::Refresh)
        );
        let controls = assets.edit_controls(&state);
        for &(action, bounds) in controls
            .iter()
            .filter(|(action, _)| *action != crate::business_edit::Action::Apply)
        {
            state.pointer(
                &assets,
                Some([
                    (bounds[0] + bounds[2]) as i32,
                    (bounds[1] + bounds[3]) as i32,
                ]),
            );
            assert!(!state.mouse(true));
            assert!(!state.mouse(false));
            assert_eq!(state.edit_request.take(), Some(action));
        }
        // Controlled snapshot adapter checks: reordering render entries must
        // retain the actual pool target; ownership loss must cancel admission.
        let owner = inspection_record(&scene.inspection_buildings[index])
            .unwrap()
            .1[10];
        let mut tracked = assets
            .open_for_owner(scene, index, Some(owner))
            .unwrap()
            .unwrap();
        let target = tracked.edit_target.unwrap();
        let (_, bounds) = controls[0];
        tracked.pointer(
            &assets,
            Some([
                (bounds[0] + bounds[2]) as i32,
                (bounds[1] + bounds[3]) as i32,
            ]),
        );
        tracked.mouse(true);
        assert!(tracked.tutorial_control_pressed());
        let mut reordered = scene.clone();
        reordered.inspection_buildings.reverse();
        assert!(
            assets
                .refresh(&reordered, scene, &mut tracked, Some(owner))
                .unwrap()
        );
        assert_eq!(
            tracked.building,
            scene.inspection_buildings.len() - 1 - index
        );
        let retained = tracked.edit_target.unwrap();
        assert_eq!(
            (retained.building, retained.business),
            (target.building, target.business)
        );
        assert!(tracked.tutorial_control_pressed());
        let mut changed = reordered.clone();
        let building = &mut changed.inspection_buildings[tracked.building];
        let record = if let Some(apartment) = &mut building.initialized_apartment {
            &mut apartment.record
        } else {
            &mut building.initialized_business.as_mut().unwrap().record
        };
        record[10] = owner.wrapping_add(1);
        assert!(
            assets
                .refresh(&changed, &reordered, &mut tracked, Some(owner))
                .unwrap()
        );
        assert!(tracked.edit_target.is_none());
        assert!(tracked.edit_request.is_none());
        assert!(!tracked.tutorial_control_pressed());
        #[cfg(feature = "capture")]
        if let Ok(prefix) = std::env::var("OPENMT2001_BUSINESS_LIVE_CAPTURE") {
            let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            if cfg!(windows) {
                descriptor.backends = wgpu::Backends::DX12;
            }
            let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
            state.prepare(&assets, &renderer).unwrap();
            crate::capture_test::capture(
                &renderer,
                state.prepared.as_ref(),
                scene,
                &format!("{prefix}-{_name}.png"),
            );
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
pub fn refresh_assets_fixture() -> Assets {
    // The refresh path reads only owner_colors, products and block_names.
    Assets {
        base: vec![],
        retail_bounds: vec![],
        apartment_bounds: vec![],
        body_color: 0,
        owner_colors: [0; 10],
        apartment_base: vec![],
        apartment_regions: vec![],
        fonts: vec![],
        tab: vec![],
        strings: vec![],
        regions: vec![],
        products: vec![],
        buttons: vec![],
        apply_buttons: vec![],
        commodity_icons: vec![],
        housing_icon: Surface::solid(),
        arrows: vec![],
        retail_numeric: vec![],
        apartment_numeric: vec![],
        numeric_arrows: vec![],
        block_names: vec![0; 52],
        remembered_row: Default::default(),
        remembered_apartment_modes: Default::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apartment_history_mouse_choices_survive_close_reopen_and_navigation() {
        use openmt2001::render_scene::{InspectionBuilding, SavedBusinessInspection};
        let mut assets = refresh_assets_fixture();
        assets.apartment_regions = vec![[-10.; 4]; 27];
        assets.apartment_regions[21] = [10., 10., 20., 20.];
        assets.apartment_regions[24] = [30., 10., 40., 20.];
        let mut record = [0; 544];
        record[0] = 1;
        record[10] = 1;
        record[0x21c] = 1;
        record[0x10..0x12].copy_from_slice(&3u16.to_le_bytes());
        record[0x12..0x14].copy_from_slice(&8u16.to_le_bytes());
        record[0x50..0x54].copy_from_slice(&17f32.to_le_bytes());
        record[0x14..0x18].copy_from_slice(&29f32.to_le_bytes());
        let buildings: Vec<_> = (0..2)
            .map(|slot| InspectionBuilding {
                category: 0,
                category_position: slot,
                saved_slot: None,
                runtime_slot: Some(slot),
                lot: [0; 4],
                height: 1,
                kind: 0,
                quality: 0,
                saved_business: None,
                initialized_business: Some(SavedBusinessInspection {
                    slot,
                    record,
                    owner_character: Some(0),
                    business_type: 0,
                    name_text_id: 0,
                    account: openmt2001::economy::BusinessAccount {
                        cost_balance: 0.,
                        balance: 0.,
                    },
                }),
                initialized_apartment: None,
                saved_owner_character: None,
                camera_entrance: None,
                bounds: [[0.; 3]; 8],
                center: [0.; 3],
                radius: 1.,
                translation: [0.; 3],
            })
            .collect();
        let scene = RefreshScene {
            buildings: &buildings,
            catalog: None,
            commodities: None,
        };
        let mut state = assets
            .open_for_owner_view(scene, 0, Some(1))
            .unwrap()
            .unwrap();
        for (point, modes) in [
            ([30, 30], [true, false]),
            ([70, 30], [true, true]),
            ([30, 30], [false, true]),
        ] {
            state.pointer(&assets, Some(point));
            assert!(!state.mouse(true));
            assert!(!state.mouse(false));
            assert_eq!(state.apartment.as_ref().unwrap().modes, modes);
            // A worker refresh must retain the shared selector owner too.
            state.receive_edit(Ok(record));
            state = assets.navigate_view(scene, &state, 1).unwrap();
            assert_eq!(state.apartment.as_ref().unwrap().modes, modes);
            state.request_close();
            for building in [1, 0] {
                state = assets
                    .open_for_owner_view(scene, building, Some(1))
                    .unwrap()
                    .unwrap();
                let apartment = state.apartment.as_ref().unwrap();
                assert_eq!(apartment.modes, modes);
                assert_eq!(apartment.tenants, if modes[0] { 8 } else { 3 });
                assert_eq!(apartment.total_rent, if modes[1] { 29. } else { 17. });
            }
        }
    }

    #[test]
    fn apartment_row_centers_values_and_draws_housing_icon_in_both_history_modes() {
        let mut assets = refresh_assets_fixture();
        assets.tab = ui::synthetic_text_font(7, 10);
        assets.strings = vec![Vec::new(); 2245];
        assets.strings[1427] = b"Lodgers".iter().map(|b| b - 32).collect();
        assets.strings[2243] = vec![b'$' - 32];
        assets.strings[2244] = vec![0x4c];
        assets.apartment_regions = vec![[0.; 4]; 18];
        // Fractional mesh bounds pin native integer rounding as well as
        // centering. No edit controls or renderer are needed by this row.
        for column in 0..5 {
            let left = 40.75 + column as f32 * 115.;
            assets.apartment_regions[13 + column] = [left, 150.75, left + 110.5, 176.25];
        }
        let icon_bounds = [43., 154., 57., 168.];
        assets.apartment_bounds = vec![("BAP_COM_COMM_ICON_ROW1".into(), icon_bounds)];
        assets.housing_icon.pixels = vec![21, 42, 63, 255];
        let mut record = [0; 544];
        record[0] = 1;
        record[0xe..0x10].copy_from_slice(&45u16.to_le_bytes());
        record[0x10..0x12].copy_from_slice(&17u16.to_le_bytes());
        record[0x12..0x14].copy_from_slice(&16u16.to_le_bytes());
        record[0x14..0x18].copy_from_slice(&288f32.to_le_bytes());
        record[0x50..0x54].copy_from_slice(&306f32.to_le_bytes());
        record[0x204..0x208].copy_from_slice(&18f32.to_le_bytes());
        let mut apartment = Apartment::from_record(&record, false, false).unwrap();
        for previous in [false, true] {
            if previous {
                apartment.toggle(0);
                apartment.toggle(1);
            }
            let expected = [
                "Lodgers",
                "$18.00",
                if previous { "16/45" } else { "17/45" },
                if previous { "$288.00" } else { "$306.00" },
                "$810",
            ];
            let mut fonts = [Surface::solid(), Surface::solid()];
            let mut surfaces = Vec::new();
            assets
                .apartment_row(&mut fonts, &mut surfaces, &apartment)
                .unwrap();
            let mut glyph = 0;
            for (column, text) in expected.into_iter().enumerate() {
                let b = assets.apartment_regions[13 + column];
                let x = b[0].trunc() + ((110.5 - text.len() as f32 * 6.) * 0.5 + 0.5).trunc();
                // Native glyph quads subtract half a pixel from the origin.
                let top = 156.5; // trunc(150.75) + trunc((25.5 - 10) / 2) - 0.5
                for index in 0..text.len() {
                    let quad = &fonts[0].vertices[(glyph + index) * 6..(glyph + index + 1) * 6];
                    let left = quad.iter().map(|v| v[0]).fold(f32::INFINITY, f32::min);
                    let y = quad.iter().map(|v| v[1]).fold(f32::INFINITY, f32::min);
                    assert_eq!([left, y], [x + index as f32 * 6. - 0.5, top], "{text}");
                    assert!(quad.iter().all(|v| v[3..6] == [1.; 3]));
                }
                glyph += text.len();
            }
            assert_eq!(fonts[0].vertices.len(), glyph * 6);
            assert!(fonts[0].alpha.iter().all(|&alpha| alpha == 255));
            assert!(fonts[1].vertices.is_empty());
            assert_eq!(surfaces.len(), 1);
            assert_eq!(surfaces[0].pixels, assets.housing_icon.pixels);
            assert_eq!(surfaces[0].vertices.len(), 6);
            assert_eq!(surfaces[0].vertices[0][..2], icon_bounds[..2]);
            assert_eq!(surfaces[0].vertices[2][..2], icon_bounds[2..]);
        }
    }

    #[test]
    fn apartment_potential_rent_wraps_and_formats_integer_money() {
        // Adjacent f32 values around 2^31, and a product beyond 2^32.
        for (rent, capacity, expected, digits) in [
            (300_000., 10_000u16, -1_294_967_296, "-1294967296"),
            (f32::from_bits(0x4eff_ffff), 1, 2_147_483_520, "2147483520"),
            (
                f32::from_bits(0x4f00_0001),
                1,
                -2_147_483_392,
                "-2147483392",
            ),
            (f32::from_bits(0x4f80_0001), 1, 512, "512"),
            // Retaining the product precision matters before truncation.
            (32_767.25, 65_535, 2_147_401_728, "2147401728"),
            (-32_767.25, 65_535, -2_147_401_728, "-2147401728"),
            // FISTP signed64 overflow returns indefinite, with low word zero.
            (f32::from_bits(0x5f00_0000), 1, 0, "0"),
            (f32::MAX, 65_535, 0, "0"),
            (-f32::MAX, 65_535, 0, "0"),
        ] {
            let mut record = [0; 544];
            record[0] = 1;
            record[0xe..0x10].copy_from_slice(&capacity.to_le_bytes());
            record[0x204..0x208].copy_from_slice(&rent.to_le_bytes());
            let apartment = Apartment::from_record(&record, false, false).unwrap();
            assert_eq!(apartment.potential_rent, expected, "{rent} * {capacity}");
            for suffix in [false, true] {
                let formatted = ui::integer_money(apartment.potential_rent, &[b'$' - 32], suffix);
                let text =
                    String::from_utf8(formatted.into_iter().map(|b| b + 32).collect()).unwrap();
                let expected = if suffix {
                    format!("{digits}$")
                } else if let Some(magnitude) = digits.strip_prefix('-') {
                    format!("-${magnitude}")
                } else {
                    format!("${digits}")
                };
                assert_eq!(text, expected);
            }
        }
    }

    fn retail_screen_x(x: f32) -> i32 {
        let clip_x = RETAIL_CAMERA[0] * x + RETAIL_CAMERA[12];
        let clip_w = RETAIL_CAMERA[3] * x + RETAIL_CAMERA[15];
        ((clip_x / clip_w + 1.) * 0.5 * 1024.).round() as i32
    }

    fn header_strings() -> Vec<Vec<u8>> {
        let mut strings = vec![Vec::new(); 1476];
        for (id, text) in RETAIL_HEADERS.into_iter().zip([
            "Substance",
            "Fees For Each",
            "Offered Worth",
            "Midwinter's Total",
            "Crate A Goal",
            "Crate A Held",
            "Tonight Total",
        ]) {
            strings[id] = text.bytes().map(|b| b - 32).collect();
        }
        strings[CONFIRM_LABEL] = vec![b'O' - 32, b'k' - 32];
        strings
    }

    fn check_header_lines(tab: &[u8], strings: &[Vec<u8>], regions: &[[f32; 4]]) {
        // Preserve the supplied advances (and therefore actual wrapping), but
        // normalize glyph heights/bearings so descenders cannot count as rows.
        let mut tab = tab.to_vec();
        for glyph in tab[4..].as_chunks_mut::<44>().0 {
            glyph[36..40].copy_from_slice(&10i32.to_le_bytes());
            glyph[40..44].copy_from_slice(&0i32.to_le_bytes());
        }
        for (column, id) in RETAIL_HEADERS.into_iter().enumerate() {
            let mut isolated = vec![Vec::new(); strings.len()];
            isolated[id] = strings[id].clone();
            let mut fonts = [Surface::solid(), Surface::solid()];
            retail_header_text(&mut fonts, &tab, &isolated, regions).unwrap();
            let mut baselines = fonts
                .iter()
                .flat_map(|f| {
                    f.vertices
                        .as_chunks::<6>()
                        .0
                        .iter()
                        .map(|q| q[0][1].to_bits())
                })
                .collect::<Vec<_>>();
            baselines.sort_unstable();
            baselines.dedup();
            assert_eq!(
                baselines.len(),
                if matches!(column, 1 | 3) { 2 } else { 1 },
                "header {id}"
            );
        }
    }

    #[test]
    fn retail_layout_preserves_mesh_columns_and_uses_full_header_widths() {
        // A generated ten-frame mesh goes through the same archive, frame,
        // region and textured-panel path as Assets::load. Earlier frames have
        // different coordinates so selecting one accidentally fails this test.
        let columns = [35., 151., 222., 315., 399., 481., 554., 635.];
        let mut rectangles = vec![[35f32, 120., 635., 145.]; 30];
        for column in 0..7 {
            rectangles[8 + column] = [columns[column], 120., columns[column + 1] - 1., 145.];
            rectangles[15 + column] = [columns[column], 145., columns[column + 1] - 1., 247.];
        }
        rectangles[13][2] = 552.; // A 71-unit held-stock title, close to the original.
        let mut mesh = vec![0u8; 164];
        for (at, value) in [(0, 120u16), (2, 30), (4, 10), (6, 9)] {
            mesh[at..at + 2].copy_from_slice(&value.to_le_bytes());
        }
        mesh[8..12].copy_from_slice(&30u32.to_le_bytes());
        for frame in 0..10 {
            for &[left, top, right, bottom] in &rectangles {
                for [x, y] in [
                    [left, -top],
                    [left, -bottom],
                    [right, -bottom],
                    [right, -top],
                ] {
                    for value in [x + if frame == 9 { 0. } else { 10. }, y, 0.5] {
                        mesh.extend(value.to_le_bytes());
                    }
                }
            }
        }
        mesh.extend(vec![0; 120 * 20]); // UVs and normals.
        for part in 0..30 {
            let mut region = [0u8; 35];
            let name = format!("REGION_{part}");
            region[..name.len()].copy_from_slice(name.as_bytes());
            region[33] = part;
            mesh.extend(region);
        }
        for part in 0..30u32 {
            let mut header = [0u8; 20];
            header[6..8].copy_from_slice(&6u16.to_le_bytes());
            header[12..16].copy_from_slice(&(part * 4).to_le_bytes());
            header[16..20].copy_from_slice(&(part * 4 + 3).to_le_bytes());
            mesh.extend(header);
        }
        mesh.extend(180u32.to_le_bytes());
        for _ in 0..30 {
            for index in [0u16, 1, 2, 0, 2, 3] {
                mesh.extend(index.to_le_bytes());
            }
        }
        mesh.extend(b"solid.tt\0");
        let mut archive = mesh.clone();
        let mut texture = vec![0u8; 60];
        for (at, value) in [
            (0, 1u32),
            (8, 1),
            (12, 1),
            (16, 1f32.to_bits()),
            (20, 1f32.to_bits()),
        ] {
            texture[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        texture.extend([255; 4]);
        archive.extend(texture);
        let mut directory = vec![0u8; 32 + 2 * 308];
        directory[..4].copy_from_slice(&3u32.to_le_bytes());
        directory[4..8].copy_from_slice(&2u32.to_le_bytes());
        for (i, name, offset, length) in [
            (0, "gamedata2/brand_new_panels/bap_v2.tm", 0, mesh.len()),
            (1, "solid.tt", mesh.len(), archive.len() - mesh.len()),
        ] {
            let at = 32 + i * 308;
            directory[at..at + name.len()].copy_from_slice(name.as_bytes());
            directory[at + 260..at + 264].copy_from_slice(&(offset as u32).to_le_bytes());
            directory[at + 264..at + 268].copy_from_slice(&(length as u32).to_le_bytes());
        }
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let (surfaces, regions) = retail_panel_frame(&index, &archive).unwrap();
        assert!(!surfaces.is_empty());
        assert_eq!(regions, rectangles);
        assert_eq!(
            columns.map(retail_screen_x),
            [56, 242, 355, 504, 638, 770, 886, 1016]
        );
        let mut tab = ui::synthetic_text_font(7, 10);
        // Spaces advance four units; the held-stock title needs 68 units, so the
        // previous four-unit inset fails while the 71-unit region fits it.
        tab[36..40].copy_from_slice(&5i32.to_le_bytes());
        check_header_lines(&tab, &header_strings(), &regions);
    }

    #[test]
    fn confirm_caption_uses_original_localized_string_id() {
        let mut strings = header_strings();
        assert_eq!(CONFIRM_LABEL, 1435);
        let mut tab = ui::synthetic_text_font(7, 10);
        // Give k and K different UVs so the emitted quads identify the string.
        let k = 4 + usize::from(b'k' - 32) * 44;
        tab[k..k + 4].copy_from_slice(&0.75f32.to_le_bytes());
        let mut fonts = [Surface::solid(), Surface::solid()];
        confirm_text(&mut fonts, &tab, &strings, [10., 10., 60., 34.]).unwrap();
        assert_eq!(fonts[0].vertices.len(), 12);
        assert_eq!(fonts[0].vertices[6][6], 0.75);
        // A localization change must reach the actual button glyphs.
        strings[1435] = vec![b'k' - 32];
        let mut fonts = [Surface::solid(), Surface::solid()];
        confirm_text(&mut fonts, &tab, &strings, [10., 10., 60., 34.]).unwrap();
        assert_eq!(fonts[0].vertices.len(), 6);
        assert_eq!(fonts[0].vertices[0][6], 0.75);
    }

    #[test]
    #[ignore = "requires original panel mesh, font and language table"]
    fn retail_layout_matches_original_mesh_and_language() {
        let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
        let archive = read("ARCHIVE_BIN");
        let index = ArchiveIndex::parse(&read("ARCHIVE_DIR"), archive.len() as u64).unwrap();
        let (_, regions) = retail_panel_frame(&index, &archive).unwrap();
        let entry = index.find("gamedata2/brand_new_panels/bap_v2.tm").unwrap();
        let mesh = openmt2001::mesh::CachedMesh::parse(
            &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
        )
        .unwrap();
        let named = openmt2001::ui_mesh::regions(&mesh, RETAIL_FRAME).unwrap();
        assert_eq!(named[2].name, "BAP_BACKING");
        for (column, name) in [
            "BAP_COMMODIDTY_TITLE",
            "BAP_COST_TITLE",
            "BAP_SELLING_TITLE",
            "BAP_YESTERDAY_TITLE",
            "BAP_STOCK_I_WANT_TITLE",
            "BAP_STOCK_I_HAVE_TITLE",
            "BAP_TODAY_TITLE",
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(named[8 + column].name, name);
            assert_eq!(regions[8 + column], named[8 + column].bounds);
        }
        assert_eq!(
            [
                retail_screen_x(regions[2][0]),
                retail_screen_x(regions[2][2])
            ],
            [55, 1016]
        );
        assert_eq!(
            std::array::from_fn::<_, 6, _>(|i| retail_screen_x(regions[9 + i][0])),
            [242, 356, 505, 639, 770, 886]
        );
        let parameter = openmt2001::fixtures::path("PARAMETERS");
        let installer = parameter.parent().unwrap().parent().unwrap();
        let tab = fs::read(installer.join("Standard/fonts/tahoma10bldnoantip.tab")).unwrap();
        let exe = openmt2001::fixtures::path("EXE");
        let language = exe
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
                let text = bytes[at..end].to_vec();
                at = end;
                text
            })
            .collect::<Vec<_>>();
        assert_eq!(strings[CONFIRM_LABEL], vec![b'O' - 32, b'k' - 32]);
        check_header_lines(&tab, &strings, &regions);
    }

    fn retail_fixture() -> (Vec<Row>, [u8; 544]) {
        let mut catalog = [[0; 116]; 45];
        catalog[0][0x4c] = 2;
        catalog[0][0x70..0x74].copy_from_slice(&5u32.to_le_bytes());
        let mut record = [0; 544];
        for (slot, (wanted, held, yesterday, today)) in [(12u16, 4u16, 3u16, 2u16), (8, 5, 7, 6)]
            .into_iter()
            .enumerate()
        {
            record[0x1e0 + slot * 2..0x1e2 + slot * 2].copy_from_slice(&wanted.to_le_bytes());
            record[0x1b8 + slot * 2..0x1ba + slot * 2].copy_from_slice(&wanted.to_le_bytes());
            let stock = 0x80 + slot * 0x34;
            record[stock..stock + 2].copy_from_slice(&held.to_le_bytes());
            record[stock + 2..stock + 4].copy_from_slice(&today.to_le_bytes());
            record[stock + 8..stock + 10].copy_from_slice(&yesterday.to_le_bytes());
        }
        let rows = rows(
            &record,
            &BusinessCatalog::from_rows(catalog),
            &[[0; 28]; 32],
            &[2, 0],
        )
        .unwrap();
        (rows, record)
    }

    #[test]
    fn price_arrow_cursor_target_survives_hold_and_excludes_disabled_rows() {
        let mut state = retail_state_fixture();
        let mut assets = refresh_assets_fixture();
        assets.regions = vec![[0.; 4]; 30];
        assets.regions[1] = [35., 100., 635., 300.];
        assets.regions[15] = [35., 145., 150., 247.];
        assets.retail_numeric = [false, true]
            .into_iter()
            .map(|increase| {
                let left = if increase { 251. } else { 211. };
                (
                    crate::business_edit::Action::Price { slot: 0, increase },
                    [left, 121., left + 13., 133.],
                )
            })
            .collect();
        for increase in [false, true] {
            let action = crate::business_edit::Action::Price { slot: 0, increase };
            let (_, [l, t, r, b]) = assets
                .edit_controls(&state)
                .into_iter()
                .find(|(candidate, _)| *candidate == action)
                .unwrap();
            state.pointer(&assets, Some([(l + r) as i32, (t + b) as i32]));
            assert_eq!(state.click_target(), Some(ClickTarget::Edit(action)));
            state.mouse(true);
            assert_eq!(state.click_target(), Some(ClickTarget::Edit(action)));
            state.mouse(false);
            assert_eq!(state.click_target(), Some(ClickTarget::Edit(action)));
            state.active_row = 1;
            assert_eq!(state.click_target(), None);
            state.active_row = 0;
        }
        state.closing = true;
        assert_eq!(state.click_target(), None);
    }

    #[test]
    fn city_press_click_adjustment_excludes_rows_and_closing_controls() {
        let mut state = retail_state_fixture();
        state.row_hover = Some(0);
        assert_eq!(state.click_target(), None);
        state.hover = true;
        assert_eq!(state.click_target(), Some(ClickTarget::Button(0)));
        state.hover = false;
        for arrow in 0..6 {
            state.arrow_hover = Some(arrow);
            assert_eq!(state.click_target(), Some(ClickTarget::Button(arrow + 1)));
        }
        state.arrow_hover = None;
        state.edit_hover = Some(crate::business_edit::Action::Apply);
        assert_eq!(state.click_target(), None, "clean Apply stays silent");
        state.dirty_terms = true;
        assert_eq!(
            state.click_target(),
            Some(ClickTarget::Edit(crate::business_edit::Action::Apply))
        );
        state.edit_hover = Some(crate::business_edit::Action::Price {
            slot: state.active_row + 1,
            increase: true,
        });
        assert_eq!(state.click_target(), None, "inactive rows stay silent");
        state.edit_hover = Some(crate::business_edit::Action::Apply);
        state.closing = true;
        assert_eq!(state.click_target(), None);
    }

    pub(super) fn retail_state_fixture() -> State {
        State {
            input_bounds: vec![[10., 10., 190., 310.]],
            edit_target: Some(crate::business_edit::Target {
                building: 0,
                business: 0,
            }),
            edit_request: None,
            edit_pending: None,
            edit_inflight: None,
            closing: false,
            dirty_terms: false,
            activity: None,
            activity_target: Some(crate::business_edit::Target {
                building: 0,
                business: 0,
            }),
            edit_hover: None,
            edit_pressed: None,
            edit_repeat: Default::default(),
            ui_tick: 0,
            edit_service_tick: 0,
            edit_queue: Default::default(),
            diagnostic: None,
            initialized: true,
            building: 0,
            rows: retail_fixture().0,
            stock_capacity: 30,
            row_hover: None,
            active_row: 0,
            apartment: None,
            name: 0,
            block_name: 0,
            owner_color: 0,
            prepared: None,
            navigation: vec![],
            requested_building: None,
            dirty: false,
            hover: false,
            pressed: false,
            arrow_hover: None,
            arrow_pressed: None,
            tutorial_control: None,
            tutorial_producer: None,
        }
    }

    #[test]
    fn retail_active_row_survives_two_business_navigation_without_enabling_remembered_row() {
        use crate::business_edit::Action;
        use openmt2001::render_scene::{InspectionBuilding, SavedBusinessInspection};
        let mut assets = refresh_assets_fixture();
        assets.products = vec![vec![2, 0]];
        assets.regions = vec![[0.; 4]; 30];
        assets.regions[1] = [35., 100., 635., 300.];
        assets.regions[15] = [35., 145., 150., 247.];
        assets.regions[5] = [40., 105., 50., 115.];
        assets.regions[29] = [100., 260., 160., 284.];
        assets.retail_numeric = (0..6)
            .flat_map(|slot| {
                [false, true].into_iter().flat_map(move |increase| {
                    [
                        (Action::Price { slot, increase }, 220.),
                        (Action::Stock { slot, increase }, 400.),
                    ]
                    .map(|(action, x)| {
                        let x = x + if increase { 15. } else { 0. };
                        (
                            action,
                            [
                                x,
                                146. + slot as f32 * 17.,
                                x + 10.,
                                160. + slot as f32 * 17.,
                            ],
                        )
                    })
                })
            })
            .collect();
        assets.tab = ui::synthetic_text_font(4, 8);
        assets.strings = vec![vec![]; APPLY_LABEL + 1];
        assets.apply_buttons = vec![Surface::solid(); 4];
        assets.numeric_arrows = (0..8)
            .map(|i| {
                let mut surface = Surface::solid();
                surface.pixels[0] = i;
                surface
            })
            .collect();
        let (_, mut record) = retail_fixture();
        record[10] = 1;
        record[0x21c] = 1;
        record[0x208] = 1; // Also submit existing pending terms after the blocked click.
        record[0x1f0..0x1f4].copy_from_slice(&3.5f32.to_le_bytes());
        let buildings: Vec<_> = (0..2)
            .map(|slot| InspectionBuilding {
                category: 0,
                category_position: slot,
                saved_slot: None,
                runtime_slot: Some(slot),
                lot: [0; 4],
                height: 1,
                kind: 0,
                quality: 0,
                saved_business: None,
                initialized_business: Some(SavedBusinessInspection {
                    slot,
                    record,
                    owner_character: Some(0),
                    business_type: 0,
                    name_text_id: 0,
                    account: openmt2001::economy::BusinessAccount {
                        cost_balance: 0.,
                        balance: 0.,
                    },
                }),
                initialized_apartment: None,
                saved_owner_character: None,
                camera_entrance: None,
                bounds: [[0.; 3]; 8],
                center: [0.; 3],
                radius: 1.,
                translation: [0.; 3],
            })
            .collect();
        let mut catalog = [[0; 116]; 45];
        catalog[0][0x4c] = 2;
        catalog[0][0x70..0x74].copy_from_slice(&5u32.to_le_bytes());
        let catalog = BusinessCatalog::from_rows(catalog);
        let commodities = [[0; 28]; 32];
        let scene = RefreshScene {
            buildings: &buildings,
            catalog: Some(&catalog),
            commodities: Some(&commodities),
        };
        let mut state = assets
            .open_for_owner_view(scene, 0, Some(1))
            .unwrap()
            .unwrap();
        state.edit_request = None;
        let up = Action::Price {
            slot: 1,
            increase: true,
        };
        let draw = |state: &State| {
            let mut surfaces = Vec::new();
            assets
                .prepare_edits(
                    state,
                    &mut surfaces,
                    &mut [Surface::solid(), Surface::solid()],
                )
                .unwrap();
            // Empty product rows submit no arrows; occupied rows have all four.
            assert_eq!(surfaces.len(), 9);
            surfaces[..8]
                .iter()
                .map(|s| s.pixels[0])
                .collect::<Vec<_>>()
        };
        assert_eq!(draw(&state), [0, 0, 4, 4, 3, 3, 7, 7]);
        state.pointer(&assets, Some([160, 335]));
        assert_eq!(state.active_row, 1);
        assert_eq!(draw(&state), [3, 3, 7, 7, 0, 0, 4, 4]);
        // Reach Next without crossing another product row, as in issue #1051.
        state.pointer(&assets, Some([90, 220]));
        state.mouse(true);
        state.mouse(false);
        let next_building = state.requested_building.take().unwrap();
        state = assets.navigate_view(scene, &state, next_building).unwrap();
        assert_eq!(state.building, 1);
        assert_eq!(state.active_row, 0);
        state.edit_request = None;
        state.pointer(&assets, Some([480, 335]));
        assert!(!state.edit_enabled(up));
        state.mouse(true);
        for _ in 0..20 {
            state.held_update();
        }
        state.mouse(false);
        assert_eq!(
            state.take_edit_request(),
            None,
            "blocked press/hold/release queues no edit"
        );
        assert_eq!(state.rows[1].price, 3.5, "pending price remains unchanged");
        state.pointer(&assets, Some([240, 540]));
        state.mouse(true);
        state.mouse(false);
        assert_eq!(state.take_edit_request(), Some(Action::Apply));
        let mut businesses = vec![[0; 544]; 600];
        for (slot, business) in businesses.iter_mut().take(2).enumerate() {
            *business = record;
            business[0x210..0x214].copy_from_slice(&(slot as u32).to_le_bytes());
        }
        let mut submitted = Vec::new();
        openmt2001::economy::submit_business_terms(&mut businesses, 0, |command, _| {
            submitted.push(command);
            Ok(())
        })
        .unwrap();
        assert_eq!(submitted.len(), 2);
        assert!(
            submitted
                .iter()
                .all(|command| command.terms.prices[1] == 3.5)
        );
        assert_eq!(businesses[1][0x1f0..0x1f4], 3.5f32.to_le_bytes());
        // Leaving the report area does not clear memory. A different row does.
        state.pointer(&assets, None);
        state.pointer(&assets, Some([480, 335]));
        assert!(!state.edit_enabled(up));
        state.pointer(&assets, Some([160, 300]));
        state.pointer(&assets, Some([480, 335]));
        state.mouse(true);
        assert_eq!(state.take_edit_request(), Some(up));
        state.mouse(false);
        let mut reopened = assets
            .open_for_owner_view(scene, 0, Some(1))
            .unwrap()
            .unwrap();
        reopened.pointer(&assets, Some([480, 335]));
        assert!(
            !reopened.edit_enabled(up),
            "opening resets arrows but retains hover memory"
        );
        let mut readonly = assets
            .open_for_owner_view(scene, 0, Some(2))
            .unwrap()
            .unwrap();
        readonly.pointer(&assets, Some([160, 300]));
        assert_eq!(
            assets.remembered_row.get(),
            1,
            "foreign business cannot change memory"
        );
        assert_eq!(draw(&readonly), [3, 3, 7, 7, 3, 3, 7, 7]);
        readonly.mouse(true);
        readonly.mouse(false);
        assert_eq!(readonly.take_edit_request(), None);
    }

    #[test]
    fn numeric_arrows_consume_ui_ticks_independently_of_redraws() {
        use crate::business_edit::Action;
        let mut assets = refresh_assets_fixture();
        assets.regions = vec![[0.; 4]; 30];
        assets.regions[1] = [12., 18., 180., 216.];
        assets.regions[15] = assets.regions[1];
        let pause = u32::from(openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS);
        for action in [
            Action::Price {
                slot: 0,
                increase: false,
            },
            Action::Price {
                slot: 0,
                increase: true,
            },
            Action::Stock {
                slot: 0,
                increase: false,
            },
            Action::Stock {
                slot: 0,
                increase: true,
            },
        ] {
            for (base, catch_up) in [(73u32, false), (u32::MAX - 3, true)] {
                let mut state = retail_state_fixture();
                assets.remembered_row.set(0);
                assets.retail_numeric = vec![(action, [20., 20., 30., 30.])];
                state.ui_tick = base;
                state.pointer(&assets, Some([50, 50]));
                state.mouse(true);
                assert_eq!(state.take_edit_request(), Some(action));
                // Many redraws without any central UI tick cannot repeat.
                for _ in 0..pause + 4 {
                    state.service_held();
                    assert_eq!(state.take_edit_request(), None, "redraw is not a UI tick");
                }
                state.pointer(&assets, Some([50, 140]));
                let mut serviced = 0;
                for elapsed in 1..=pause + 5 {
                    state.ui_tick = base.wrapping_add(elapsed);
                    if catch_up && elapsed % 3 != 0 && elapsed != pause + 5 {
                        continue;
                    }
                    state.service_held();
                    let mut pulses = 0;
                    while let Some(edit) = state.take_edit_request() {
                        assert_eq!(edit, action, "capture keeps row and direction");
                        pulses += 1;
                    }
                    assert_eq!(pulses, elapsed.saturating_sub(pause) - serviced);
                    serviced = elapsed.saturating_sub(pause);
                    state.service_held();
                    assert_eq!(state.take_edit_request(), None, "same tick is silent");
                }
                assert_eq!(serviced, 5);
                state.mouse(false);
                state.ui_tick = state.ui_tick.wrapping_add(pause + 3);
                state.service_held();
                assert_eq!(state.take_edit_request(), None, "release stays silent");
            }
        }
    }

    #[test]
    fn numeric_arrows_press_repeat_and_release_without_an_extra_edit() {
        use crate::business_edit::Action;
        let actions = (0..6)
            .flat_map(|slot| {
                [
                    Action::Price {
                        slot,
                        increase: false,
                    },
                    Action::Price {
                        slot,
                        increase: true,
                    },
                    Action::Stock {
                        slot,
                        increase: false,
                    },
                    Action::Stock {
                        slot,
                        increase: true,
                    },
                ]
            })
            .chain([
                Action::Rent { increase: false },
                Action::Rent { increase: true },
            ]);
        for action in actions {
            let mut state = retail_state_fixture();
            if let Action::Price { slot, .. } | Action::Stock { slot, .. } = action {
                state.active_row = slot;
            }
            state.edit_hover = Some(action);
            state.mouse(true);
            assert_eq!(state.take_edit_request(), Some(action), "initial press");
            for _ in 1..=10 {
                state.held_update();
                assert_eq!(state.take_edit_request(), None, "repeat delay");
            }
            // A worker reply may lag input; neither repeat may replace the other.
            let (_sender, receiver) = std::sync::mpsc::channel();
            state.edit_pending = Some(receiver);
            state.held_update();
            state.held_update();
            state.mouse(false);
            assert_eq!(state.take_edit_request(), Some(action));
            assert_eq!(state.take_edit_request(), Some(action));
            assert_eq!(state.take_edit_request(), None, "release is silent");
            state.held_update();
            assert_eq!(state.take_edit_request(), None);
        }
    }

    /// Hold a numeric arrow through the real press, tick service and worker
    /// round trip with a fake 50 Hz clock. `frames` lists the redraw times in
    /// ms; the worker answers every request before the next redraw. Returns
    /// the steps applied by the last redraw before `release_ms`, the steps
    /// applied two redraws after the release, and the steps after many more.
    fn held_arrow_run(frames: &[u32], release_ms: u32) -> (u32, u32, u32) {
        use crate::business_edit::Action;
        let mut assets = refresh_assets_fixture();
        assets.regions = vec![[0.; 4]; 30];
        assets.regions[1] = [12., 18., 180., 216.];
        assets.regions[15] = assets.regions[1];
        let action = Action::Price {
            slot: 0,
            increase: false,
        };
        assets.remembered_row.set(0);
        assets.retail_numeric = vec![(action, [20., 20., 30., 30.])];
        let mut state = retail_state_fixture();
        let base = 1000u32;
        state.ui_tick = base;
        state.pointer(&assets, Some([50, 50]));
        state.mouse(true);
        let applied = std::cell::Cell::new(0u32);
        let frame = |state: &mut State, now_ms: u32| {
            state.ui_tick = base + now_ms / 20;
            state.service_held();
            state.poll_edits(|_, sent, steps, reply| {
                assert_eq!(sent, action);
                applied.set(applied.get() + steps);
                reply.send(Ok([0; 544])).unwrap();
                Ok(())
            });
        };
        let mut before_release = 0;
        let mut released = false;
        let mut after_release = Vec::new();
        for &now in frames {
            if now >= release_ms && !released {
                released = true;
                state.mouse(false);
            }
            frame(&mut state, now);
            if !released {
                before_release = applied.get();
            } else {
                after_release.push(applied.get());
            }
        }
        (
            before_release,
            after_release.get(1).copied().unwrap_or(0),
            after_release.last().copied().unwrap_or(0),
        )
    }

    fn evenly(frame_ms: u32, until_ms: u32) -> Vec<u32> {
        (1..=until_ms / frame_ms).map(|n| n * frame_ms).collect()
    }

    #[test]
    fn held_numeric_arrow_steps_follow_ticks_not_frames() {
        let pause = u32::from(openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS);
        // A 3 s hold, then release, then 4 more seconds of redraws.
        for frame_ms in [20, 40, 100, 167, 250, 333] {
            let frames = evenly(frame_ms, 7000);
            let last_before = frames.iter().rev().find(|&&t| t < 3000).unwrap();
            // The press edit plus one pulse per held tick after the delay.
            let expected = 1 + (last_before / 20).saturating_sub(pause);
            let (before, soon, settled) = held_arrow_run(&frames, 3000);
            assert!(before <= soon, "{frame_ms} ms frames: counters");
            assert_eq!(
                settled, expected,
                "{frame_ms} ms frames: steps of a 3 s hold"
            );
            assert_eq!(
                soon, settled,
                "{frame_ms} ms frames: nothing keeps moving after release"
            );
        }
    }

    #[test]
    fn stalled_frame_cannot_run_a_held_arrow_away() {
        let pause = u32::from(openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS);
        // Redraws at 50 Hz up to 1 s, then nothing for 30 s, then one redraw.
        let mut frames = evenly(20, 1000);
        frames.push(31_000);
        let (before, _, _) = held_arrow_run(&frames, 40_000);
        let normal = 1 + 50 - pause;
        assert!(
            before > normal && before <= normal + ui::HELD_CATCH_UP_TICKS,
            "a 30 s stall adds at most one bounded catch-up, got {before}"
        );
    }

    #[test]
    fn opening_refresh_preserves_the_numeric_tutorial_producer_until_its_reply() {
        use crate::business_edit::Action;
        let (_, mut record) = retail_fixture();
        let mut state = retail_state_fixture();
        // open_view starts with Refresh; input can arrive before its reply.
        state.edit_request = Some(Action::Refresh);
        let price = Action::Price {
            slot: 0,
            increase: true,
        };
        state.edit_hover = Some(price);
        state.mouse(true);
        state.mouse(false);
        assert_eq!(state.take_tutorial_producer(), None);
        let refresh = state.take_edit_request().unwrap();
        assert_eq!(refresh, Action::Refresh);
        state.edit_inflight = Some(refresh);
        assert!(!state.receive_edit(Ok(record)));
        assert_eq!(state.take_tutorial_producer(), None);
        assert_eq!(state.take_tutorial_control(), None);
        let action = state.take_edit_request().unwrap();
        assert_eq!(action, price);
        assert_eq!(state.take_edit_request(), None);
        state.edit_inflight = Some(action);
        record[0x1ec..0x1f0].copy_from_slice(&1.6f32.to_le_bytes());
        // Original 0x419d3c..0x419da7 mutates the price before tutorial7.
        assert!(!state.receive_edit(Ok(record)));
        assert_eq!(state.rows[0].price, 1.6);
        assert_eq!(state.take_tutorial_producer(), Some((41, 7)));
        assert_eq!(state.take_tutorial_producer(), None);
        assert_eq!(state.take_tutorial_control(), None);
    }

    #[test]
    fn numeric_repeat_cancels_on_release_focus_loss_and_loss_of_ownership() {
        use crate::business_edit::Action;
        let mut assets = refresh_assets_fixture();
        assets.regions = vec![[0.; 4]; 30];
        assets.retail_numeric = vec![(
            Action::Stock {
                slot: 0,
                increase: true,
            },
            [10., 10., 20., 20.],
        )];
        for cancel in 0..3 {
            let mut state = retail_state_fixture();
            state.pointer(&assets, Some([30, 30]));
            state.mouse(true);
            assert!(state.take_edit_request().is_some());
            match cancel {
                0 => state.end_edit_repeat(),
                1 => state.cancel_press(),
                _ => state.edit_target = None,
            }
            for _ in 0..20 {
                state.held_update();
            }
            state.mouse(false);
            assert_eq!(state.take_edit_request(), None);
        }
    }

    #[test]
    fn numeric_repeat_keeps_its_row_when_dragged_over_another_row() {
        use crate::business_edit::Action;
        let mut assets = refresh_assets_fixture();
        assets.regions = vec![[0.; 4]; 30];
        assets.regions[1] = [12., 18., 180., 216.];
        assets.regions[15] = [12., 18., 180., 216.];
        for action in [
            Action::Price {
                slot: 0,
                increase: false,
            },
            Action::Price {
                slot: 0,
                increase: true,
            },
            Action::Stock {
                slot: 0,
                increase: false,
            },
            Action::Stock {
                slot: 0,
                increase: true,
            },
        ] {
            for routed_release in [false, true] {
                let mut state = retail_state_fixture();
                assets.remembered_row.set(0);
                assets.retail_numeric = vec![(action, [20., 20., 30., 30.])];
                state.pointer(&assets, Some([50, 50]));
                state.mouse(true);
                assert_eq!(state.take_edit_request(), Some(action));
                // Move during the initial repeat delay, then service enough
                // invented frames to observe a pulse without encoding its timing.
                state.pointer(&assets, Some([50, 140]));
                let mut repeated = false;
                for _ in 0..37 {
                    state.held_update();
                    if let Some(edit) = state.take_edit_request() {
                        assert_eq!(edit, action, "keep the pressed row and direction");
                        repeated = true;
                    }
                }
                assert!(
                    repeated,
                    "crossing a row must not cancel the captured arrow"
                );
                assert_eq!(state.active_row, 0);
                assert_eq!(assets.remembered_row.get(), 0);
                if routed_release {
                    state.end_edit_repeat();
                } else {
                    state.mouse(false);
                }
                state.pointer(&assets, Some([50, 140]));
                assert_eq!(state.active_row, 1, "release restores row selection");
                assert_eq!(assets.remembered_row.get(), 1);
                for _ in 0..37 {
                    state.held_update();
                    assert_eq!(state.take_edit_request(), None);
                }
            }
        }
    }

    #[test]
    fn numeric_repeat_continues_off_control_until_release() {
        let mut state = retail_state_fixture();
        let action = crate::business_edit::Action::Stock {
            slot: 0,
            increase: true,
        };
        state.edit_hover = Some(action);
        state.mouse(true);
        for _ in 0..10 {
            state.held_update();
        }
        assert_eq!(state.take_edit_request(), Some(action));
        state.edit_hover = None;
        state.held_update();
        assert_eq!(state.take_edit_request(), Some(action));
        state.mouse(false);
        state.held_update();
        assert_eq!(state.take_edit_request(), None);
        state.cancel_press();
        state.held_update();
        assert_eq!(state.take_edit_request(), None);
    }

    #[test]
    fn repeated_edits_remain_ordered_ahead_of_ok_submission() {
        use crate::business_edit::Action;
        let mut state = retail_state_fixture();
        let plus = Action::Price {
            slot: 0,
            increase: true,
        };
        let minus = Action::Stock {
            slot: 1,
            increase: false,
        };
        state.edit_hover = Some(plus);
        state.mouse(true);
        for _ in 0..12 {
            state.held_update();
        }
        state.mouse(false);
        state.active_row = 1;
        state.edit_hover = Some(minus);
        state.mouse(true);
        state.mouse(false);
        state.request_close();
        for expected in [plus, plus, plus, minus, Action::Apply] {
            assert_eq!(state.take_edit_request(), Some(expected));
        }
    }

    #[test]
    fn activity_samples_refresh_visible_rows_and_close_without_ok_event() {
        use openmt2001::business_report::activity;
        let mut state = retail_state_fixture();
        let (report, stream) = activity::subscribe(0, 0);
        state.activity = Some(stream);
        let mut catalog = [[0; 116]; 45];
        catalog[0][0x4c] = 2;
        catalog[0][0x70..0x74].copy_from_slice(&5u32.to_le_bytes());
        let (_, mut record) = retail_fixture();
        let old = state.rows[0].today;
        record[0x82..0x84].copy_from_slice(&77u16.to_le_bytes());
        assert!(!state.poll_activity().unwrap());
        assert_eq!(state.rows[0].today, old);
        report.tick(false, || {
            Ok(Some(activity::Sample {
                business: 0,
                record,
                catalog: BusinessCatalog::from_rows(catalog),
                commodities: [[0; 28]; 32],
                products: vec![2, 0],
                capacity: 40,
            }))
        });
        assert!(!state.poll_activity().unwrap());
        assert_eq!(state.rows[0].today, 77);
        assert_eq!(state.stock_capacity, 40);
        assert!(state.edit_target.is_some()); // periodic dispatch retains shown controls
        assert!(!report.tick(false, || Ok(None)));
        assert!(state.poll_activity().unwrap());
        assert!(state.take_tutorial_control().is_none());
        assert!(state.take_tutorial_producer().is_none());
    }
    #[test]
    fn residential_activity_refresh_keeps_selected_history_modes() {
        use openmt2001::business_report::activity;
        let mut state = retail_state_fixture();
        let mut record = [0; 544];
        record[..4].copy_from_slice(&1u32.to_le_bytes());
        record[0xe..0x10].copy_from_slice(&10u16.to_le_bytes());
        record[0x204..0x208].copy_from_slice(&3f32.to_le_bytes());
        state.apartment = Some(Apartment::from_record(&record, true, true).unwrap());
        let (report, stream) = activity::subscribe(0, 1);
        state.activity = Some(stream);
        record[0x12..0x14].copy_from_slice(&7u16.to_le_bytes());
        record[0x14..0x18].copy_from_slice(&21f32.to_le_bytes());
        report.tick(false, || {
            Ok(Some(activity::Sample {
                business: 0,
                record,
                catalog: BusinessCatalog::from_rows([[0; 116]; 45]),
                commodities: [[0; 28]; 32],
                products: vec![],
                capacity: 0,
            }))
        });
        state.poll_activity().unwrap();
        let apartment = state.apartment.as_ref().unwrap();
        assert_eq!(apartment.modes, [true, true]);
        assert_eq!((apartment.tenants, apartment.total_rent), (7, 21.));
        assert_eq!(apartment.potential_rent, 30);
    }
    #[test]
    fn live_scene_refresh_preserves_sample_until_activity_even_after_removal() {
        let assets = refresh_assets_fixture();
        let mut state = retail_state_fixture();
        let (_report, stream) = openmt2001::business_report::activity::subscribe(0, 0);
        state.activity = Some(stream);
        let old = state.rows[0].today;
        let prepared = assets
            .prepare_refresh(
                RefreshScene {
                    buildings: &[],
                    catalog: None,
                    commodities: None,
                },
                &[],
                &state,
                None,
            )
            .unwrap()
            .unwrap();
        prepared.commit(&mut state);
        assert_eq!(state.rows[0].today, old);
        assert!(state.activity.is_some());
    }
    #[test]
    fn ok_submits_before_closing_retail_and_apartment_even_if_displayed_terms_are_clean() {
        use crate::business_edit::Action;
        for apartment in [false, true] {
            for dirty in [false, true] {
                let (_, mut record) = retail_fixture();
                record[0x208] = u8::from(dirty);
                let mut state = retail_state_fixture();
                if apartment {
                    record[..4].copy_from_slice(&1u32.to_le_bytes());
                    state.apartment = Some(Apartment::from_record(&record, false, false).unwrap());
                }
                state.dirty_terms = dirty;
                state.hover = true;
                assert!(!state.mouse(true));
                assert!(
                    !state.mouse(false),
                    "retain the report until submission succeeds"
                );
                assert_eq!(state.take_tutorial_control(), None);
                assert_eq!(state.take_edit_request(), Some(Action::Apply));
                state.edit_inflight = Some(Action::Apply);
                record[0x208] = 0;
                assert!(state.receive_edit(Ok(record)));
                assert!(!state.dirty_terms);
                assert_eq!(
                    state.take_tutorial_control(),
                    if apartment { None } else { Some(53) }
                );
            }
        }
    }

    #[test]
    fn close_finishes_queued_and_inflight_edits_and_keeps_failures_open() {
        use crate::business_edit::Action;
        let (_, mut record) = retail_fixture();
        let mut state = retail_state_fixture();
        let action = Action::Price {
            slot: 0,
            increase: true,
        };
        state.edit_request = Some(action);
        assert!(!state.request_close());
        assert_eq!(state.take_edit_request(), Some(action));
        state.edit_inflight = Some(action);
        record[0x208] = 1;
        assert!(!state.receive_edit(Ok(record)));
        assert_eq!(state.take_tutorial_control(), Some(7));
        assert_eq!(state.take_edit_request(), Some(Action::Apply));
        state.edit_inflight = Some(Action::Apply);
        assert!(!state.receive_edit(Err("submission failed".into())));
        assert_eq!(state.take_tutorial_control(), None);
        assert_eq!(state.take_edit_request(), None);
        assert!(!state.closing);
    }

    #[test]
    fn ok_queues_dirty_owned_terms_in_slot_order_and_applies_after_25_ticks() {
        use crate::business_edit::Action;
        use openmt2001::economy::{LocalBusinessCommands, submit_business_terms};
        let mut businesses = vec![[0; 544]; 600];
        for (slot, owner, active) in [(2, 1, 1), (4, 2, 1), (6, 1, 0), (8, 1, 1)] {
            let record = &mut businesses[slot];
            record[10] = owner;
            record[0x21c] = active;
            record[0x208] = 1;
            record[0x210..0x214].copy_from_slice(&(slot as u32).to_le_bytes());
            record[0x20c..0x210].copy_from_slice(&(-1i32).to_le_bytes());
        }
        businesses[8][0] = 1;
        businesses[2][0x1ec..0x1f0].copy_from_slice(&1.1f32.to_le_bytes());
        businesses[2][0x1e0..0x1e2].copy_from_slice(&3i16.to_le_bytes());
        businesses[8][0x204..0x208].copy_from_slice(&2.1f32.to_le_bytes());
        let mut commands = LocalBusinessCommands::default();
        let mut submitted = Vec::new();
        for slot in [2, 8] {
            let mut report = retail_state_fixture();
            if slot == 8 {
                report.apartment =
                    Some(Apartment::from_record(&businesses[slot], false, false).unwrap());
            }
            // The first OK submits both businesses; the second queues nothing.
            assert!(!report.request_close());
            assert_eq!(report.take_edit_request(), Some(Action::Apply));
            submit_business_terms(&mut businesses, 0, |command, records| {
                assert_eq!(records[command.business_index as usize][0x208], 0);
                submitted.push(command.business_index);
                commands.submit(command, 100, true, |_| panic!("terms applied early"))
            })
            .unwrap();
            report.edit_inflight = Some(Action::Apply);
            assert!(report.receive_edit(Ok(businesses[slot])));
        }
        assert_eq!(submitted, [2, 8]);
        assert_eq!(
            businesses[4][0x208], 1,
            "other player's dirty record survives"
        );
        assert_eq!(businesses[6][0x208], 1, "inactive record survives");
        let mut applied = Vec::new();
        let mut apply = |command: &openmt2001::economy::PendingBusinessTerms| {
            applied.push(command.business_index);
            openmt2001::save::restore::apply_business_terms_without_tenant_callback(
                &mut businesses,
                command.business_index,
                &command.terms,
            )
        };
        commands
            .drain(&mut [124, 0], |_| panic!("terms applied before tick 125"))
            .unwrap();
        commands.drain(&mut [125, 0], &mut apply).unwrap();
        assert_eq!(applied, [2, 8]);
        assert_eq!(&businesses[2][0x1c4..0x1c8], &1.1f32.to_le_bytes());
        assert_eq!(&businesses[2][0x1b8..0x1ba], &3i16.to_le_bytes());
        assert_eq!(&businesses[8][0x1dc..0x1e0], &2.1f32.to_le_bytes());
    }

    #[test]
    fn navigation_and_cancel_press_do_not_submit_terms() {
        for next in [false, true] {
            let mut state = retail_state_fixture();
            state.navigation = vec![0, 1];
            state.dirty_terms = true;
            state.arrow_hover = Some(if next { 5 } else { 4 });
            assert!(!state.mouse(true));
            assert!(!state.mouse(false));
            assert_eq!(state.requested_building, Some(1));
            assert_eq!(state.take_edit_request(), None);
            // Opening Options cancels presses while preserving the report.
            state.cancel_press();
            assert_eq!(state.take_edit_request(), None);
            assert!(state.dirty_terms);
        }
    }

    #[test]
    fn clamped_edit_enables_apply_even_when_refresh_returns_clean_terms() {
        use crate::business_edit::Action;
        let (_, record) = retail_fixture();
        for action in [
            Action::Price {
                slot: 0,
                increase: false,
            },
            Action::Stock {
                slot: 0,
                increase: true,
            },
            Action::Stock {
                slot: 0,
                increase: false,
            },
        ] {
            let mut state = retail_state_fixture();
            state.edit_inflight = Some(action);
            state.receive_edit(Ok(record));
            assert!(state.dirty_terms);
            assert_eq!(state.take_tutorial_control(), Some(7));
            state.edit_inflight = Some(Action::Refresh);
            state.receive_edit(Ok(record));
            assert!(state.dirty_terms);
            assert_eq!(state.take_tutorial_control(), None);
            state.edit_inflight = Some(Action::Apply);
            state.receive_edit(Ok(record));
            assert!(!state.dirty_terms);
        }
    }

    #[test]
    #[ignore = "requires original scripts and models for the real business command queue"]
    fn ok_submits_player_wide_terms_before_closing_and_delayed_consumption() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                use crate::business_edit::{Action, Target, edit};
                use openmt2001::session::{
                    CommandAssets, Inputs, Policy, Session, character_names, load_era_styles,
                };
                let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
                let executable = read("OPENMT2001_EXE");
                let archive = read("OPENMT2001_ARCHIVE_BIN");
                let directory = read("OPENMT2001_ARCHIVE_DIR");
                let build = read("OPENMT2001_BUILD_FILE");
                let parameters = read("OPENMT2001_PARAMETERS");
                let timetable = read("OPENMT2001_TIMETABLE");
                let image = openmt2001::pe::PeImage::parse(&executable).unwrap();
                let board = openmt2001::board::Board::from_v14(&image).unwrap();
                let file = openmt2001::build_file::BuildFile::parse(&build).unwrap();
                let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
                let exe = openmt2001::fixtures::path("EXE");
                let scripts = exe.parent().unwrap().join("scripts");
                let names = character_names(
                    &image,
                    &exe.parent()
                        .unwrap()
                        .parent()
                        .unwrap()
                        .join("US/language/usa"),
                )
                .unwrap();
                let mut session = Session::initialize(
                    Inputs {
                        tree_locators: None,
                        image: &image,
                        board: &board,
                        file: &file,
                        people: openmt2001::people::PeopleModels::load(&image, &index, &archive)
                            .unwrap(),
                        vehicle_models: openmt2001::traffic::road::models::Models::from_original(
                            &image, &index, &archive,
                        )
                        .unwrap(),
                        transport_models: openmt2001::traffic::models::Models::from_original(
                            &image, &index, &archive,
                        )
                        .unwrap(),
                        road_routes: read("OPENMT2001_ROAD_ROUTE_TABLE"),
                        scripts: &scripts,
                        parameters: std::str::from_utf8(&parameters).unwrap(),
                        era_styles: load_era_styles(
                            openmt2001::fixtures::path("PARAMETERS").parent().unwrap(),
                        )
                        .unwrap(),
                        timetable: std::str::from_utf8(&timetable).unwrap(),
                        scenario: "SCENARIO3",
                        difficulty: 0,
                        selected_character: 4,
                        profile_name: b"Business report validation",
                        character_names: &names,
                    },
                    Policy {
                        seed: 0x12345678,
                        auxiliary_prior_bytes: [0; 0x11c],
                    },
                )
                .unwrap();
                let assets = CommandAssets {
                    image: &image,
                    board: &board,
                    file: &file,
                };
                // Controlled active records in a real initialized session. Ownership
                // and a retail catalog are test setup; edits and queue execution use
                // the same entry points as the running report.
                let active = session
                    .world
                    .ledgers
                    .businesses
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| r[0x21c] != 0)
                    .take(3)
                    .map(|(i, _)| i)
                    .collect::<Vec<_>>();
                assert_eq!(active.len(), 3);
                let target = |business: usize, record: &[u8; 544]| Target {
                    business,
                    building: usize::from(u16::from_le_bytes(record[8..10].try_into().unwrap())),
                };
                let retail = target(active[0], &session.world.ledgers.businesses[active[0]]);
                let apartment = target(active[1], &session.world.ledgers.businesses[active[1]]);
                for &business in &active {
                    session.world.ledgers.businesses[business][10] = 1;
                    session.world.ledgers.businesses[business][0x208] = 0;
                }
                session.world.ledgers.businesses[active[2]][10] = 2;
                session.world.ledgers.businesses[active[2]][0x208] = 1;
                let record = &mut session.world.ledgers.businesses[retail.business];
                record[..4].fill(0);
                record[4..8].copy_from_slice(&2u32.to_le_bytes());
                record[0x1b8..0x204].fill(0);
                record[0x1c4..0x1c8].copy_from_slice(&0.1f32.to_le_bytes());
                record[0x1ec..0x1f0].copy_from_slice(&0.1f32.to_le_bytes());
                let original = *record;
                let mut state = retail_state_fixture();
                state.edit_target = Some(retail);
                for action in [
                    Action::Stock {
                        slot: 0,
                        increase: false,
                    },
                    Action::Price {
                        slot: 0,
                        increase: false,
                    },
                ] {
                    let record = edit(&mut session, &assets, retail, action).unwrap();
                    assert_eq!(&record[0x1e0..0x204], &original[0x1e0..0x204]);
                    state.edit_inflight = Some(action);
                    state.receive_edit(Ok(record));
                    assert!(state.dirty_terms);
                    assert_eq!(state.take_tutorial_control(), Some(7));
                    state.take_tutorial_producer();
                }
                // A quota-limited increment also enables Apply without changing units.
                let building = &session.world.buildings[retail.building];
                let info = session.world.catalog.info.row(2).unwrap();
                let capacity = openmt2001::economy::stock_capacity(
                    (i32::from(building[7]) - i32::from(building[5]) + 1)
                        * (i32::from(building[6]) - i32::from(building[4]) + 1),
                    building[8],
                    f32::from_le_bytes(info[0x58..0x5c].try_into().unwrap()),
                );
                let fraction = f32::from_bits(session.world.catalog.products[2][0][1]);
                let capacity = (f64::from(capacity) * f64::from(fraction)).trunc() as i16;
                session.world.ledgers.businesses[retail.business][0x1e0..0x1e2]
                    .copy_from_slice(&capacity.to_le_bytes());
                let action = Action::Stock {
                    slot: 0,
                    increase: true,
                };
                let record = edit(&mut session, &assets, retail, action).unwrap();
                assert_eq!(
                    i16::from_le_bytes(record[0x1e0..0x1e2].try_into().unwrap()),
                    capacity
                );
                state.edit_inflight = Some(action);
                state.receive_edit(Ok(record));
                assert!(state.dirty_terms);
                state.take_tutorial_control();
                state.take_tutorial_producer();
                let price = edit(
                    &mut session,
                    &assets,
                    retail,
                    Action::Price {
                        slot: 0,
                        increase: true,
                    },
                )
                .unwrap();
                let old_rent =
                    session.world.ledgers.businesses[apartment.business][0x1dc..0x1e0].to_vec();
                let rent = edit(
                    &mut session,
                    &assets,
                    apartment,
                    Action::Rent { increase: true },
                )
                .unwrap();
                let terms_count = |session: &Session<'_>| {
                    session
                        .live_commands
                        .snapshot()
                        .unwrap()
                        .iter()
                        .filter(|(_, _, _, _, c)| {
                            matches!(c, openmt2001::live_commands::Command::Terms(_))
                        })
                        .count()
                };
                assert_eq!(terms_count(&session), 0);
                let due = session.world.clock.timing[0] + 25;
                for (target, record) in [(retail, price), (apartment, rent)] {
                    let mut report = retail_state_fixture();
                    report.edit_target = Some(target);
                    let apartment = record[..4] == [1, 0, 0, 0];
                    if apartment {
                        report.apartment =
                            Some(Apartment::from_record(&record, false, false).unwrap());
                    }
                    report.dirty_terms = pending_terms(&record);
                    assert!(!report.request_close());
                    assert_eq!(report.take_tutorial_control(), None);
                    let action = report.take_edit_request().unwrap();
                    assert_eq!(action, Action::Apply);
                    let result = edit(&mut session, &assets, target, action).unwrap();
                    report.edit_inflight = Some(action);
                    assert!(report.receive_edit(Ok(result)));
                    assert_eq!(
                        report.take_tutorial_control(),
                        if apartment { None } else { Some(53) }
                    );
                }
                assert_eq!(
                    &session.world.ledgers.businesses[retail.business][0x1b8..0x1dc],
                    &original[0x1b8..0x1dc]
                );
                assert_eq!(
                    &session.world.ledgers.businesses[apartment.business][0x1dc..0x1e0],
                    old_rent
                );
                assert_eq!(terms_count(&session), 2);
                assert_eq!(session.world.ledgers.businesses[active[2]][0x208], 1);
                session.world.clock.timing[0] = due - 1;
                session.drain_commands(&assets, |_| Ok(())).unwrap();
                assert_eq!(terms_count(&session), 2);
                assert_eq!(
                    &session.world.ledgers.businesses[retail.business][0x1c4..0x1c8],
                    &original[0x1c4..0x1c8]
                );
                session.world.clock.timing[0] = due;
                session.drain_commands(&assets, |_| Ok(())).unwrap();
                assert_eq!(terms_count(&session), 0);
                assert_eq!(
                    &session.world.ledgers.businesses[retail.business][0x1c4..0x1c8],
                    &price[0x1ec..0x1f0]
                );
                assert_eq!(
                    &session.world.ledgers.businesses[apartment.business][0x1dc..0x1e0],
                    &rent[0x204..0x208]
                );
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn retail_columns_center_values_without_moving_commodity_labels() {
        let mut tab = vec![0; 4 + 96 * 44];
        tab[..4].copy_from_slice(&96u32.to_le_bytes());
        for glyph in tab[4..].as_chunks_mut::<44>().0.iter_mut() {
            glyph[32..36].copy_from_slice(&8i32.to_le_bytes());
            glyph[36..40].copy_from_slice(&10i32.to_le_bytes());
        }
        // The seven-unit advance makes the centering exercise native rounding.
        for column in 0..7 {
            let mut fonts = [Surface::solid(), Surface::solid()];
            let bounds = [40.25, 140.25, 141.25, 242.25];
            retail_row_text(&mut fonts, &tab, &[0, 0], bounds, column, 2).unwrap();
            let expected_x = if column == 0 { 61.5 } else { 83.5 };
            assert_eq!(fonts[0].vertices[0][0], expected_x, "column {column}");
            assert_eq!(fonts[0].vertices[0][1], 185.5);
            // All four totals use native style 4: centered both horizontally
            // and vertically, with the same unscaled font advances.
            if column < 4 {
                let mut totals = [Surface::solid(), Surface::solid()];
                ui::text_widget_style4(&mut totals, &tab, &[0, 0], bounds, 0xffffffff).unwrap();
                assert_eq!(totals[0].vertices[0][0], 83.5);
                assert_eq!(totals[0].vertices[0][1], 195.5);
            }
        }
    }

    #[test]
    fn pointer_moves_full_width_translucent_band_between_occupied_rows() {
        let mut state = retail_state_fixture();
        let mut assets = refresh_assets_fixture();
        assets.regions = vec![[0.; 4]; 30];
        assets.regions[1] = [35., 100., 635., 300.];
        assets.regions[15] = [35., 145., 150., 247.];
        for (point, expected) in [
            (Some([80, 300]), Some(0)),
            (Some([1000, 335]), Some(1)),
            (Some([1000, 370]), None), // Empty third row.
            (Some([1300, 300]), None),
            (None, None),
        ] {
            let previous = state.row_hover;
            state.pointer(&assets, point);
            assert_eq!(state.row_hover, expected);
            assert_eq!(state.dirty, previous != expected);
            state.dirty = false;
            let band = retail_row_band(&assets.regions, state.row_hover);
            if let Some(row) = expected {
                let b = retail_row_bounds(&assets.regions, row);
                assert_eq!(band.vertices.len(), 6);
                assert_eq!(band.vertices[0][..2], [35., 145. + row as f32 * 17.]);
                assert_eq!(band.vertices[2][..2], [635., b[3]]);
                assert_eq!(band.alpha, [0xcc; 6]);
                assert_eq!(
                    band.vertices[0][3..6],
                    [55. / 255., 71. / 255., 138. / 255.]
                );
            } else {
                assert!(band.vertices.is_empty());
            }
        }
        // Hover works while a worker edit is pending and on read-only businesses.
        state.edit_target = None;
        state.pointer(&assets, Some([80, 335]));
        assert_eq!(state.row_hover, Some(1));
        let (_sender, pending) = std::sync::mpsc::channel();
        state.edit_pending = Some(pending);
        state.pointer(&assets, Some([80, 300]));
        assert_eq!(state.row_hover, Some(0));
    }

    #[test]
    fn stock_totals_share_building_capacity_and_refresh_after_apply() {
        let (mut rows, mut record) = retail_fixture();
        let mut info = [0; 116];
        info[0x58..0x5c].copy_from_slice(&1.25f32.to_le_bytes());
        let capacity = retail_capacity([9, 3, 4, 3], 2, &info);
        assert_eq!(capacity, 30);
        assert_eq!(retail_totals(&rows, capacity), ["10", "20/30", "9/30", "8"]);
        record[0x1e0..0x1e2].copy_from_slice(&15u16.to_le_bytes());
        record[0x80..0x82].copy_from_slice(&11u16.to_le_bytes());
        refresh_retail_rows(&mut rows, &record).unwrap();
        assert_eq!(
            retail_totals(&rows, capacity),
            ["10", "23/30", "16/30", "8"]
        );
    }

    #[test]
    fn apply_uses_original_disabled_and_active_images() {
        for (hover, pressed, phase) in [
            (false, false, 0),
            (true, false, 1),
            (true, true, 2),
            (false, true, 0),
        ] {
            let (image, color) = apply_presentation(false, hover, pressed);
            assert_eq!(APPLY_TEXTURES[image], [85, 86, 87][phase]);
            assert_eq!(color, 0xffffffff);
            let (image, color) = apply_presentation(true, hover, pressed);
            assert_eq!(APPLY_TEXTURES[image], 143);
            assert_eq!(color, 0xffffffff);
        }
    }

    #[test]
    fn apply_draws_native_hover_then_held_in_retail_and_apartment_reports() {
        use crate::business_edit::Action;
        let mut assets = refresh_assets_fixture();
        assets.regions = vec![[0.; 4]; 30];
        assets.apartment_regions = vec![[0.; 4]; 27];
        assets.regions[29] = [100., 100., 160., 124.];
        assets.apartment_regions[20] = [200., 100., 260., 124.];
        assets.tab = ui::synthetic_text_font(4, 8);
        assets.strings = vec![vec![]; APPLY_LABEL + 1];
        assets.strings[APPLY_LABEL] = b"Enact".iter().map(|b| b - 32).collect();
        assets.apply_buttons = APPLY_TEXTURES
            .map(|id| {
                let mut s = Surface::solid();
                s.pixels[0] = id as u8;
                s
            })
            .to_vec();
        let draw_apply = |state: &State, expected| {
            let mut surfaces = Vec::new();
            let mut fonts = vec![Surface::solid(); 2];
            assets
                .prepare_edits(state, &mut surfaces, &mut fonts)
                .unwrap();
            assert_eq!(surfaces.len(), 1);
            assert_eq!(surfaces[0].pixels[0], expected);
            assert_eq!(surfaces[0].alpha, [255; 6]);
            assert!(
                fonts
                    .iter()
                    .flat_map(|s| &s.vertices)
                    .all(|v| v[3..6] == [1.; 3])
            );
        };
        for apartment in [false, true] {
            let mut state = retail_state_fixture();
            if apartment {
                let mut record = [0; 544];
                record[0] = 1;
                state.apartment = Some(Apartment::from_record(&record, false, false).unwrap());
            }
            let point = if apartment { [440, 220] } else { [240, 220] };
            draw_apply(&state, 143);
            state.dirty_terms = true;
            draw_apply(&state, 85);
            state.pointer(&assets, Some(point));
            draw_apply(&state, 86);
            state.mouse(true);
            draw_apply(&state, 87);
            assert_eq!(state.edit_request, None);
            state.mouse(false);
            assert_eq!(state.edit_request.take(), Some(Action::Apply));
            draw_apply(&state, 86);
            state.pointer(&assets, None);
            draw_apply(&state, 85);
            let (_sender, pending) = std::sync::mpsc::channel();
            state.edit_pending = Some(pending);
            draw_apply(&state, 143);
        }
    }

    #[test]
    fn apply_stays_enabled_after_reverting_stock_and_price_until_submission() {
        let (_, mut record) = retail_fixture();
        assert!(!pending_terms(&record));
        record[0x208] = 1;
        record[0x1e0..0x1e2].copy_from_slice(&13u16.to_le_bytes());
        assert!(pending_terms(&record));
        record[0x1e0..0x1e2].copy_from_slice(&12u16.to_le_bytes());
        assert!(pending_terms(&record));
        record[0x1ec..0x1f0].copy_from_slice(&1.5f32.to_le_bytes());
        assert!(pending_terms(&record));
        record[0x1ec..0x1f0].copy_from_slice(&0f32.to_le_bytes());
        assert!(pending_terms(&record));
        record[0x1e0..0x1e2].copy_from_slice(&13u16.to_le_bytes());
        record[0x208] = 0;
        assert!(!pending_terms(&record));
    }

    #[test]
    fn authoritative_edit_replies_refresh_totals_and_apply_admission() {
        use crate::business_edit::Action;
        let (_, mut record) = retail_fixture();
        let mut state = retail_state_fixture();
        let mut assets = refresh_assets_fixture();
        assets.regions = vec![[0.; 4]; 30];
        assets.regions[29] = [100., 100., 160., 124.];
        let apply = |state: &mut State| {
            state.pointer(&assets, Some([240, 220]));
            state.mouse(true);
            state.mouse(false);
            state.edit_request.take()
        };
        assert_eq!(apply(&mut state), None);
        record[0x208] = 1;
        record[0x1e0..0x1e2].copy_from_slice(&13u16.to_le_bytes());
        state.edit_inflight = Some(Action::Stock {
            slot: 0,
            increase: true,
        });
        state.receive_edit(Ok(record));
        assert_eq!(retail_totals(&state.rows, state.stock_capacity)[1], "21/30");
        assert_eq!(apply(&mut state), Some(Action::Apply));
        let (_sender, pending) = std::sync::mpsc::channel();
        state.edit_pending = Some(pending);
        assert_eq!(apply(&mut state), None);
        state.edit_pending = None;
        record[0x1e0..0x1e2].copy_from_slice(&12u16.to_le_bytes());
        state.edit_inflight = Some(Action::Stock {
            slot: 0,
            increase: false,
        });
        state.receive_edit(Ok(record));
        assert_eq!(apply(&mut state), Some(Action::Apply));
        record[0x1e0..0x1e2].copy_from_slice(&14u16.to_le_bytes());
        record[0x208] = 0;
        state.edit_inflight = Some(Action::Apply);
        state.receive_edit(Ok(record));
        assert_eq!(retail_totals(&state.rows, state.stock_capacity)[1], "22/30");
        assert_eq!(apply(&mut state), None);
    }

    #[test]
    fn every_commodity_row_submits_its_own_icon_in_the_mesh_region() {
        let (rows, _) = retail_fixture();
        let mut assets = refresh_assets_fixture();
        assets.commodity_icons = (0..3)
            .map(|i| {
                let mut surface = Surface::solid();
                surface.pixels[0] = i;
                surface
            })
            .collect();
        assets.retail_bounds = vec![
            ("BAP_COMM_ICON_ROW1".into(), [41., 140., 55., 154.]),
            ("BAP_COMM_ICON_ROW2".into(), [41., 157., 55., 171.]),
        ];
        let mut surfaces = Vec::new();
        assets
            .prepare_commodity_icons(&rows, &mut surfaces)
            .unwrap();
        assert_eq!(surfaces.len(), rows.len());
        for (slot, surface) in surfaces.iter().enumerate() {
            assert_eq!(surface.pixels[0], rows[slot].commodity as u8);
            assert_eq!(surface.vertices.len(), 6);
            assert_eq!(surface.vertices[0][..2], assets.retail_bounds[slot].1[..2]);
            assert_eq!(surface.vertices[2][..2], assets.retail_bounds[slot].1[2..]);
        }
    }

    #[test]
    fn panel_backings_preserve_translucent_stock_and_solid_edit_columns() {
        let palette = super::retail_palette(0xbb000a28, 0x0000ff00);
        for name in [
            "BAP_BOTTOM_AREA",
            "BAP_COMMODITY_LIST",
            "BAP_COST_LIST",
            "BAP_YESTERDAY_LIST",
            "BAP_STOCK_I_HAVE_LIST",
            "BAP_TODAY_LIST",
        ] {
            assert_eq!(
                palette.iter().find(|p| p.0 == name).unwrap().1,
                [0xbb000a28; 4]
            );
        }
        for name in ["BAP_SELLING_LIST", "BAP_STOCK_I_WANT_LIST"] {
            assert_eq!(
                palette.iter().find(|p| p.0 == name).unwrap().1,
                [0xff202a53; 4]
            );
        }
        assert_eq!(
            palette.iter().find(|p| p.0 == "BAP_TOTAL_LABEL").unwrap().1,
            [0x6d4f94b0; 4]
        );
    }

    #[test]
    #[ignore = "original43aca0/416440/44309c numeric geometry and texture oracle"]
    fn matches_native_retail_numeric_controls() {
        check_numeric_controls(false);
    }
    #[test]
    #[ignore = "original43aca0/40af10/44309c apartment geometry and texture oracle"]
    fn matches_native_apartment_numeric_controls() {
        check_numeric_controls(true);
    }
    fn check_numeric_controls(apartment: bool) {
        use crate::business_edit::Action;
        let directory = std::fs::read(openmt2001::fixtures::path("ARCHIVE_DIR")).unwrap();
        let archive = std::fs::read(openmt2001::fixtures::path("ARCHIVE_BIN")).unwrap();
        let index =
            openmt2001::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let entry = index
            .find(if apartment {
                "gamedata2/brand_new_panels/bap_apartments_v2.tm"
            } else {
                "gamedata2/brand_new_panels/bap_v2.tm"
            })
            .unwrap();
        let mesh = openmt2001::mesh::CachedMesh::parse(
            &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
        )
        .unwrap();
        let regions = openmt2001::ui_mesh::regions(&mesh, if apartment { 0 } else { 9 })
            .unwrap()
            .into_iter()
            .map(|region| (region.name, region.bounds))
            .collect::<Vec<_>>();
        let controls = if apartment {
            super::apartment_numeric_controls(&regions)
        } else {
            super::retail_numeric_controls(&regions)
        }
        .unwrap();
        let bytes = std::fs::read(openmt2001::fixtures::path(if apartment {
            "NATIVE_APARTMENT_CONTROLS"
        } else {
            "NATIVE_ADJUSTMENT_CONTROLS"
        }))
        .unwrap();
        assert_eq!(&bytes[..8], b"MTBAPCTL");
        let mut words = bytes[8..]
            .chunks_exact(4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()));
        assert_eq!(words.next(), Some(0x037f));
        assert_eq!(words.next(), Some(if apartment { 2 } else { 24 }));
        for (action, bounds) in controls {
            let id = words.next().unwrap();
            let increase = id % 2 != 0;
            let native_action = if apartment {
                assert!(matches!(id, 8 | 9));
                Action::Rent { increase }
            } else if id < 22 {
                Action::Price {
                    slot: ((id - 10) / 2) as usize,
                    increase,
                }
            } else {
                Action::Stock {
                    slot: ((id - 22) / 2) as usize,
                    increase,
                }
            };
            assert_eq!(action, native_action);
            for value in bounds {
                assert_eq!(words.next(), Some(value.to_bits()));
            }
            assert_eq!(words.next(), Some(0.5f32.to_bits()));
            for &texture in &super::RETAIL_ARROW_TEXTURES[usize::from(increase) * 4..][..4] {
                assert_eq!(words.next(), Some(texture as u32));
            }
        }
        assert_eq!(words.next(), None);
    }
    #[test]
    #[ignore = "private original retail draw fixture"]
    fn matches_native_retail_palette() {
        check_palette("OPENMT2001_NATIVE_BAP_STYLE", false);
    }
    #[test]
    #[ignore = "private original apartment draw fixture"]
    fn matches_native_apartment_palette() {
        check_palette("OPENMT2001_NATIVE_APARTMENT_STYLE", true);
    }
    fn check_palette(key: &str, apartment: bool) {
        let bytes = std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        assert_eq!(&bytes[..8], b"MTBAPCLR");
        let mut at = 8;
        fn word(bytes: &[u8], at: &mut usize) -> u32 {
            let value = u32::from_le_bytes(bytes[*at..*at + 4].try_into().unwrap());
            *at += 4;
            value
        }
        for _ in 0..word(&bytes, &mut at) {
            let owner = word(&bytes, &mut at);
            let actual = if apartment {
                super::apartment_palette(0xbb000a28, owner)
            } else {
                super::retail_palette(0xbb000a28, owner)
            };
            assert_eq!(word(&bytes, &mut at) as usize, actual.len());
            for (name, colors) in actual {
                let length = word(&bytes, &mut at) as usize;
                assert_eq!(name.as_bytes(), &bytes[at..at + length]);
                at += length;
                assert_eq!(colors, std::array::from_fn(|_| word(&bytes, &mut at)));
            }
        }
        assert_eq!(at, bytes.len());
    }

    #[test]
    #[ignore = "private original apartment navigation fixture"]
    fn matches_native_apartment_navigation() {
        check_navigation("OPENMT2001_NATIVE_APARTMENT_NAVIGATION", 1);
    }
    #[test]
    #[ignore = "private original retail navigation fixture"]
    fn matches_native_retail_navigation() {
        check_navigation("OPENMT2001_NATIVE_RETAIL_NAVIGATION", 0);
    }
    fn check_navigation(env: &str, kind: u8) {
        let bytes = std::fs::read(openmt2001::fixtures::path(env)).unwrap();
        assert_eq!(&bytes[..8], b"MTAPNAV2");
        let mut at = 8;
        fn word(b: &[u8], at: &mut usize) -> usize {
            let v = u32::from_le_bytes(b[*at..*at + 4].try_into().unwrap());
            *at += 4;
            v as usize
        }
        for _ in 0..word(&bytes, &mut at) {
            let records = &bytes[at..at + 600 * 544];
            at += 600 * 544;
            for _ in 0..word(&bytes, &mut at) {
                let slot = word(&bytes, &mut at);
                let count = word(&bytes, &mut at);
                let selected = word(&bytes, &mut at);
                let actual = super::business_order(
                    records
                        .chunks_exact(544)
                        .enumerate()
                        .map(|(slot, r)| (slot, r.try_into().unwrap())),
                    records[slot * 544 + 0xa],
                    kind,
                );
                assert_eq!(actual.len(), count);
                for &value in &actual {
                    assert_eq!(value, word(&bytes, &mut at));
                }
                assert_eq!(actual[selected], slot);
                for next in [false, true] {
                    assert_eq!(
                        super::navigation_index(selected, count, next),
                        word(&bytes, &mut at)
                    );
                }
            }
        }
        assert_eq!(at, bytes.len());
    }
    #[test]
    #[ignore = "private original apartment refresh fixture"]
    fn matches_native_apartment_adjustment() {
        check_apartment_fixture("OPENMT2001_NATIVE_APARTMENT_ADJUSTMENT");
    }
    #[test]
    #[ignore = "private original refresh applied to initialized apartment records"]
    fn matches_native_initialized_apartment_adjustment() {
        check_apartment_fixture("OPENMT2001_NATIVE_INITIALIZED_APARTMENT_ADJUSTMENT");
    }
    fn check_apartment_fixture(key: &str) {
        let bytes = std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        assert_eq!(&bytes[..8], b"MTAPAR02");
        let mut at = 8;
        fn word(b: &[u8], at: &mut usize) -> u32 {
            let v = u32::from_le_bytes(b[*at..*at + 4].try_into().unwrap());
            *at += 4;
            v
        }
        for _ in 0..word(&bytes, &mut at) {
            let slot = word(&bytes, &mut at);
            let tenants = word(&bytes, &mut at) != 0;
            let income = word(&bytes, &mut at) != 0;
            let row = super::Apartment::from_record(
                bytes[at..at + 544].try_into().unwrap(),
                tenants,
                income,
            )
            .unwrap();
            at += 544;
            for (offset, format, a, b) in [
                (0x1644, 1, row.rent.to_bits(), 0),
                (0x17f8, 3, u32::from(row.tenants), u32::from(row.capacity)),
                (0x19ac, 1, row.total_rent.to_bits(), 0),
                (0x1b60, 2, row.potential_rent as u32, 0),
            ] {
                assert_eq!(
                    [
                        word(&bytes, &mut at),
                        word(&bytes, &mut at),
                        word(&bytes, &mut at),
                        word(&bytes, &mut at)
                    ],
                    [offset, format, a, b],
                    "apartment {slot}"
                );
            }
        }
        for _ in 0..word(&bytes, &mut at) {
            let arrow = word(&bytes, &mut at) as usize;
            let before = word(&bytes, &mut at) != 0;
            let expected = word(&bytes, &mut at) != 0;
            let mut record = [0u8; 544];
            record[0] = 1;
            let mut apartment = super::Apartment::from_record(&record, before, before).unwrap();
            apartment.toggle(arrow / 2);
            assert_eq!(apartment.modes[arrow / 2], expected);
            assert_eq!(apartment.modes[1 - arrow / 2], before);
        }
        assert_eq!(at, bytes.len());
    }
    #[test]
    #[ignore = "private original Business Adjustment row fixture"]
    fn matches_native_business_adjustment() {
        let bytes =
            std::fs::read(openmt2001::fixtures::path("NATIVE_BUSINESS_ADJUSTMENT")).unwrap();
        assert_eq!(&bytes[..8], b"MTBAPR01");
        let mut at = 8;
        fn word(b: &[u8], at: &mut usize) -> u32 {
            let v = u32::from_le_bytes(b[*at..*at + 4].try_into().unwrap());
            *at += 4;
            v
        }
        let ni = word(&bytes, &mut at) as usize;
        let nc = word(&bytes, &mut at) as usize;
        let info =
            openmt2001::business_pool::BusinessCatalog::from_rows(std::array::from_fn(|i| {
                bytes[at + i * 116..at + (i + 1) * 116].try_into().unwrap()
            }));
        at += ni;
        let commodities =
            std::array::from_fn(|i| bytes[at + i * 28..at + (i + 1) * 28].try_into().unwrap());
        at += nc;
        for _ in 0..word(&bytes, &mut at) {
            let slot = word(&bytes, &mut at);
            let _kind = word(&bytes, &mut at);
            let product = word(&bytes, &mut at);
            let record = bytes[at..at + 544].try_into().unwrap();
            at += 544;
            let row = super::rows(record, &info, &commodities, &[product])
                .unwrap()
                .remove(0);
            let mut refreshed = vec![super::Row {
                price: 0.,
                yesterday: 0,
                wanted: 0,
                stock: 0,
                today: 0,
                ..row.clone()
            }];
            super::refresh_retail_rows(&mut refreshed, record).unwrap();
            assert_eq!(refreshed[0].price.to_bits(), row.price.to_bits());
            assert_eq!(refreshed[0].yesterday, row.yesterday);
            assert_eq!(refreshed[0].wanted, row.wanted);
            assert_eq!(refreshed[0].stock, row.stock);
            assert_eq!(refreshed[0].today, row.today);
            let values = [
                row.name,
                row.cost.to_bits(),
                row.price.to_bits(),
                u32::from(row.yesterday),
                row.wanted as u32,
                u32::from(row.stock),
                u32::from(row.today),
            ];
            assert_eq!(word(&bytes, &mut at), 7);
            for (column, value) in values.into_iter().enumerate() {
                assert_eq!(word(&bytes, &mut at), 0x2e64 + column as u32 * 6 * 0x1b4);
                assert_eq!(
                    word(&bytes, &mut at),
                    match column {
                        0 => 0,
                        1 | 2 => 1,
                        _ => 2,
                    },
                    "business{slot} column{column} native formatter",
                );
                assert_eq!(
                    word(&bytes, &mut at),
                    value,
                    "business{slot} column{column}"
                );
            }
        }
        assert_eq!(at, bytes.len());
    }
}

// Inert resources for CPU input routing; never rendered or played.
#[cfg(any(test, feature = "test-support"))]
impl Assets {
    pub fn routing_test_fixture() -> Self {
        Self {
            base: Default::default(),
            retail_bounds: Default::default(),
            apartment_bounds: Default::default(),
            body_color: Default::default(),
            owner_colors: std::array::from_fn(|_| Default::default()),
            apartment_base: Default::default(),
            apartment_regions: Default::default(),
            fonts: Default::default(),
            tab: Default::default(),
            strings: Default::default(),
            regions: Default::default(),
            products: Default::default(),
            buttons: Default::default(),
            apply_buttons: Default::default(),
            commodity_icons: Default::default(),
            housing_icon: crate::ui::Surface::solid(),
            arrows: Default::default(),
            retail_numeric: Default::default(),
            apartment_numeric: Default::default(),
            numeric_arrows: Default::default(),
            block_names: Default::default(),
            remembered_row: Default::default(),
            remembered_apartment_modes: Default::default(),
        }
    }
}
