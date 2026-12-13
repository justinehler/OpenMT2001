//! Original40f260 Locator business list and live report navigation.
use crate::ui::{self, Surface};
use openmt2001::content_path::ContentPath as _;
use openmt2001::executable::text_fields::TextEntry;
#[path = "locator/activity.rs"]
pub mod activity;
#[path = "locator/citizen_panel.rs"]
mod citizen_panel;
pub use citizen_panel::CitizenTarget;
#[path = "locator/navigator_report.rs"]
mod navigator_report;
#[path = "locator/report_text.rs"]
pub mod report_text;
#[path = "locator/strategic.rs"]
pub mod strategic;
#[path = "toolbar_collapse.rs"]
pub mod toolbar_collapse;
use openmt2001::{
    archive::ArchiveIndex,
    business_pool::BusinessCatalog,
    pe::PeImage,
    render::{PreparedScene, Renderer},
    render_scene::{InspectionBuilding, Scene},
    texture::TextureSet,
};
use std::{fs, path::Path};

/// 41e1e8..41e22c creates the clickable title child from AREA1's left,
/// top and right and AREA2's bottom, independently of the colored backing.
fn property_title_action_bounds(first: [f32; 4], second: [f32; 4]) -> [f32; 4] {
    [first[0], first[1], first[2], second[3]]
}

fn property_title_control(bounds: [f32; 4], point: [f32; 2]) -> Option<u32> {
    crate::cursor::control_hover(bounds, Some(point))
        .then_some(crate::utility_report::PROPERTY_TITLE_CONTROL)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct OwnedRow {
    label: u32,
    building: Option<usize>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Row {
    label: u32,
    kind: u32,
}
#[derive(Clone)]
pub struct RuntimeInputs {
    pub catalog: BusinessCatalog,
    pub commodities: [[u8; 0x1c]; 32],
    pub memberships: [u32; 5],
    pub owned_eligible: [bool; 52],
}
impl RuntimeInputs {
    pub fn from_world(world: &openmt2001::level_startup::World) -> Self {
        Self {
            catalog: world.catalog.info.clone(),
            commodities: world.commodities.rows,
            memberships: world.commodities.memberships,
            owned_eligible: std::array::from_fn(|category| {
                let record = &world.categories[category];
                record[4] == 1
                    && record[0x90] & 1 == 0
                    && i32::from_le_bytes(record[0x8c..0x90].try_into().unwrap()) <= 45
            }),
        }
    }
}
pub struct Assets {
    base: Vec<Surface>,
    property_base: Vec<Surface>,
    welcome_body_bounds: [f32; 4],
    /// "major.minor" the player's own executable prints in the welcome panel.
    welcome_version: String,
    property_title_bounds: [f32; 4],
    property_title_action_bounds: [f32; 4],
    property_title_text_bounds: [f32; 4],
    navigator_title_bounds: [f32; 4],
    property_title_icon: Surface,
    citizen_title_icon: Surface,
    property_title_fonts: Vec<Surface>,
    property_title_tab: Vec<u8>,
    icon: Surface,
    player_icon: Surface,
    city_icon: Surface,
    poll_icon: Surface,
    city_tabs: [Surface; 4],
    locator_tabs: [Surface; 3],
    owned_eligible: [bool; 52],
    utility_tabs: [Surface; 2],
    property_tabs: [Surface; 5],
    property_side_icons: [Surface; 3],
    pub property_side_bounds: [[f32; 4]; 3],
    toolbar_closed_base: Vec<Surface>,
    toolbar_transition_frames: Vec<Vec<Surface>>,
    toolbar_disabled: Surface,
    offer_buttons: [[Surface; 3]; 3],
    display: [u32; 2],
    offer_arrows: [[Surface; 4]; 2],
    period_arrows: [[[Surface; 3]; 2]; 3],
    pub period_bounds: [[f32; 4]; 2],
    pub amount_arrow_bounds: [[f32; 4]; 2],
    pub offer_button_bounds: [f32; 4],
    pub rights_button_bounds: [f32; 4],
    rights_fonts: Vec<Surface>,
    rights_tab: Vec<u8>,
    /// Font2 (tahoma11noantip, 4c1380) for the LEASE BLOCK / SELL LEASE label.
    offer_button_fonts: Vec<Surface>,
    offer_button_tab: Vec<u8>,
    pub currency_suffix: bool,
    pub property_lease_available: [bool; 52],
    player_buttons: [[Surface; 4]; 10],
    pub city_layout: ui::MppModes,
    city_header: [f32; 4],
    city_tab_sizes: [[u32; 2]; 3],
    city_button_sizes: [[u32; 2]; 3],
    city_modes: ui::MppModes,
    city_tab_size: [u32; 2],
    city_button_size: [u32; 2],
    city_slider_widths: [u32; 3],
    people_selector: [f32; 4],
    /// Generic images 13..=17, the tab-row backings of `ui::TabState`.
    tab_backings: [Surface; 5],
    /// Generic images 195 (raised) and 196, the tab strip behind each row.
    strip_tabs: [Surface; 2],
    /// P_MAIN_MAIN_WINDOW, where the tab strips start.
    main_window: [f32; 4],
    prestige_star: Surface,
    people_dot: Surface,
    rights_icon: Surface,
    /// Generic image 92 (slot 0x68af98): the polled-block marker of 0x42b180.
    poll_marker: Surface,
    people_palette: [u32; 3],
    text_palette: [u32; 18],
    people_arrows: [[Surface; 3]; 2],
    ownership_icons: [Surface; 10],
    ownership_fonts: Vec<Surface>,
    ownership_tab: Vec<u8>,
    ownership_label_widths: [f32; 52],
    short_labels: [Vec<u8>; 52],
    ownership_report_labels: [Vec<u8>; 52],
    civic_icons: [Option<(Surface, u32)>; 52],
    ownership_styles: [(u32, Option<usize>); 11],
    star_size: [u32; 2],
    star_bias: f64,
    category_centers: [[f32; 2]; 52],
    icon_backgrounds: [Surface; 3],
    city_icon_backgrounds: [Surface; 4],
    fonts: Vec<Surface>,
    tab: Vec<u8>,
    strings: Vec<Vec<u8>>,
    order: [u32; 45],
    citizen_business_labels: [u32; 45],
    owner_palette: [u32; 10],
    commodity_order: [u32; 32],
    memberships: [u32; 5],
    block_labels: [Vec<u8>; 52],
    title_labels: [Vec<u8>; 52],
    board_currency: Vec<u8>,
    bounds: [f32; 4],
    report_bounds: [[f32; 4]; 2],
    list: [f32; 4],
    scrollbar: [f32; 4],
    scrollbar_textures: [[Surface; 4]; 2],
}
// Native 0x42ad50 expresses projected markers in a 640x480 screen canvas.
// Aspect expands that canvas with the world, preserving marker dimensions;
// the legacy layouts retain the exact original coordinates and projection.
pub(crate) fn world_overlay_canvas(renderer: &Renderer, world_size: [f32; 2]) -> [f32; 2] {
    if renderer.aspect_ui_enabled() {
        world_size.map(|side| side * 0.5)
    } else {
        [640., 480.]
    }
}

fn world_overlay_point(clip: glam::Vec4, canvas: [f32; 2]) -> [f32; 2] {
    [
        (clip.x / clip.w + 1.) * (canvas[0] * 0.5),
        (1. - clip.y / clip.w) * (canvas[1] * 0.5),
    ]
}

/// 0x4055f0 places both period arrows using normalized active-image dimensions.
fn period_arrow_bounds([l, t, r, _]: [f32; 4], [width, height]: [u32; 2]) -> [[f32; 4]; 2] {
    let aw = width as f32;
    let ah = height as f32;
    [
        [l + aw, t + 45., l + 2. * aw, t + 45. + ah],
        [r - 3. * aw, t + 45., r - 2. * aw, t + 45. + ah],
    ]
}

fn period_arrow_images(generic: &TextureSet<'_>) -> [[Surface; 3]; 2] {
    [97usize, 101].map(|first| {
        [first, first + 2, first + 1].map(|i| Surface::from_cached_texture(&generic.textures[i]))
    })
}

impl Assets {
    pub fn apply_board(
        &mut self,
        board: &openmt2001::packed_language::PackedLanguage,
        blocks: &[openmt2001::board::Block],
    ) -> Result<(), String> {
        crate::board_selection::overlay(&mut self.strings, board)?;
        for block in blocks {
            let row = block.text_id - 2242 + 1;
            self.block_labels[block.id] = board.row(row)?.to_vec();
            self.short_labels[block.id] = board.row(row + 1)?.to_vec();
            self.ownership_report_labels[block.id] = board.row(row + 2)?.to_vec();
            self.title_labels[block.id] = board.row(row + 3)?.to_vec();
            self.ownership_label_widths[block.id] =
                ui::text_width(&self.ownership_tab, board.row(row + 1)?, 1.)? as f32;
        }
        self.board_currency = board.row(2)?.to_vec();
        self.currency_suffix = board.row(3)?.first() != Some(&0x4c);
        Ok(())
    }

    #[cfg(all(any(test, feature = "test-support"), feature = "capture"))]
    pub fn verify_fresh_property(
        &self,
        report: &crate::block_information::Report,
        scene: &Scene,
        category: usize,
        scenario: &str,
    ) {
        let rail_capture = std::env::var("OPENMT2001_FRESH_RAILROAD_CAPTURE").ok();
        let land_capture = std::env::var("OPENMT2001_FRESH_LAND_RENT_CAPTURE").ok();
        let Some(prefix) = land_capture
            .clone()
            .or_else(|| rail_capture.clone())
            .or_else(|| std::env::var("OPENMT2001_FRESH_PROPERTY_CAPTURE").ok())
        else {
            return;
        };
        assert!(report.initialized && report.available(category));
        assert!(scene.saved_players.is_empty());
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let categories: Vec<_> = if land_capture.is_some() {
            vec![category]
        } else if rail_capture.is_some() {
            assert!(report.railroads.is_some());
            report.railroad_categories.to_vec()
        } else {
            std::iter::once(category)
                .chain(report.utility_categories)
                .collect()
        };
        for (i, category) in categories.into_iter().enumerate() {
            let (panel, _) = self.block_panel(&renderer, report, category).unwrap();
            crate::capture_test::capture(
                &renderer,
                Some(&panel),
                scene,
                &format!("{prefix}-{scenario}-{i}.png"),
            );
            if report.categories[category].is_some()
                || report.utility_categories.contains(&category)
                || report.railroad_categories.contains(&category)
            {
                let mut view = crate::utility_report::View::default();
                view.select(Some(category));
                let [l, t, r, b] = self.city_layout.buttons[1];
                self.utility_pointer(&mut view, Some([(l + r) as i32, (t + b) as i32]));
                assert!(view.mouse(true));
                assert!(view.mouse(false));
                assert!(view.details);
                let (panel, _) = self
                    .property_panel(&renderer, report, category, &view)
                    .unwrap();
                crate::capture_test::capture(
                    &renderer,
                    Some(&panel),
                    scene,
                    &format!("{prefix}-{scenario}-{i}-details.png"),
                );
            }
        }
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn verify_fresh_players(
        &self,
        scene: &Scene,
        players: crate::player_info::State,
        scenario: &str,
    ) {
        assert!(scene.saved_players.is_empty());
        assert!(players.fresh);
        let mut state = self.people_state().unwrap();
        state.attach_players(players);
        // Player icon is available independently of saved-only Locator controls.
        assert!(self.contains(&state, [32, 180]));
        assert!(!self.contains(&state, [32, 225]));
        state.mouse(self, scene, Some([32, 180]), true);
        state.mouse(self, scene, Some([32, 180]), false);
        assert!(state.body_open() && state.player_info);
        for (position, player) in state.player_display_order().into_iter().enumerate() {
            let rect = self.city_layout.buttons[position];
            let point = [(rect[0] + rect[2]) as i32, (rect[1] + rect[3]) as i32];
            state.mouse(self, scene, Some(point), true);
            state.mouse(self, scene, Some(point), false);
            assert_eq!(state.player.players[state.player.selected], player);
            assert_eq!(
                state.player.rows,
                crate::player_info::report(&state.player.records[player], true).unwrap()
            );
        }
        state.mouse(self, scene, Some([300, 164]), true);
        state.mouse(self, scene, Some([300, 164]), false);
        assert!(!state.player.today);
        let selected = state.player.players[state.player.selected];
        assert_eq!(
            state.player.rows,
            crate::player_info::report(&state.player.records[selected], false).unwrap()
        );
        #[cfg(feature = "capture")]
        if let Ok(prefix) = std::env::var("OPENMT2001_FRESH_PLAYER_CAPTURE") {
            let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            if cfg!(windows) {
                descriptor.backends = wgpu::Backends::DX12;
            }
            let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
            for today in [false, true] {
                state.player.today = today;
                state.player.selected = 0;
                state.player.refresh().unwrap();
                let panel = self.prepare(&renderer, &state, scene).unwrap();
                crate::capture_test::capture(
                    &renderer,
                    Some(&panel),
                    scene,
                    &format!("{prefix}-{scenario}-{today}.png"),
                );
            }
        }
        let _ = scenario;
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
        let (mut base, regions) = ui::panel_frame_base(
            index,
            archive,
            "gamedata2/brand_new_panels/main_panel_v2.tm",
            &(0..9).collect::<Vec<_>>(),
            9,
        )?;
        let payload = |name: &str| -> Result<&[u8], String> {
            let e = index.find(name).ok_or("missing Locator asset")?;
            archive
                .get(e.offset as usize..(e.offset + e.length) as usize)
                .ok_or("Locator asset range".into())
        };
        let panel_mesh = openmt2001::mesh::CachedMesh::parse(payload(
            "gamedata2/brand_new_panels/main_panel_v2.tm",
        )?)?;
        let (mut toolbar_closed_base, _) = ui::panel_frame_base(
            index,
            archive,
            "gamedata2/brand_new_panels/main_panel_v2.tm",
            &(0..12).collect::<Vec<_>>(),
            0,
        )?;
        let closed_regions = openmt2001::ui_mesh::regions(&panel_mesh, 0)?;
        let strip = closed_regions
            .iter()
            .find(|r| r.name == "P_MAIN_VERTCAL_BAR_BACKING")
            .ok_or("closed toolbar strip missing")?
            .bounds;
        let mut strip_backing = Surface::solid();
        strip_backing.rect(strip, [0xff777777, 0x66777777, 0x66777777, 0xff777777]);
        toolbar_closed_base.push(strip_backing);
        let toolbar_transition_frames = (1..=9)
            .map(|frame| {
                let (mut surfaces, _) = ui::panel_frame_base(
                    index,
                    archive,
                    "gamedata2/brand_new_panels/main_panel_v2.tm",
                    &(0..12).collect::<Vec<_>>(),
                    frame,
                )?;
                let regions = openmt2001::ui_mesh::regions(&panel_mesh, frame)?;
                let strip = regions
                    .iter()
                    .find(|r| r.name == "P_MAIN_VERTCAL_BAR_BACKING")
                    .ok_or("toolbar transition strip missing")?
                    .bounds;
                let mut backing = Surface::solid();
                backing.rect(strip, [0xff777777, 0x66777777, 0x66777777, 0xff777777]);
                surfaces.push(backing);
                Ok(surfaces)
            })
            .collect::<Result<Vec<_>, String>>()?;
        let property_title_bounds = openmt2001::ui_mesh::regions(&panel_mesh, 9)?
            .into_iter()
            .find(|r| r.name == "P_MAIN_TITLE_AREA_BACKING")
            .ok_or("property title backing missing")?
            .bounds;
        let title_regions = openmt2001::ui_mesh::regions(&panel_mesh, 9)?;
        let title_area = |name| -> Result<[f32; 4], String> {
            title_regions
                .iter()
                .find(|r| r.name == name)
                .map(|r| r.bounds)
                .ok_or_else(|| format!("property {name} missing"))
        };
        let navigator_title_bounds = navigator_report::title_bounds(
            title_area("P_MAIN_TITLE_AREA1")?,
            title_area("P_MAIN_TITLE_AREA2")?,
        );
        let property_title_action_bounds = property_title_action_bounds(
            title_area("P_MAIN_TITLE_AREA1")?,
            title_area("P_MAIN_TITLE_AREA2")?,
        );
        let mut property_title_text_bounds = title_area("P_MAIN_TITLE_AREA1")?;
        property_title_text_bounds[0] += 10.;
        property_title_text_bounds[2] += 10.;
        property_title_text_bounds[3] = title_area("P_MAIN_TITLE_AREA2")?[3];
        let mut property_base = base.clone();
        property_base.push(ui::mpp_background_title(
            &panel_mesh,
            9,
            image,
            Some([0; 4]),
        )?);
        base.push(ui::mpp_background(&panel_mesh, 9, image)?);
        let generic = TextureSet::parse(payload("gamedata2/GenericTextures640/textures.gtd")?)
            .map_err(|e| e.to_string())?;
        // Shared MPP mode1 icon, submitted by original 41edb0 at (35,5).
        let mut property_title_icon = Surface::from_cached_texture(&generic.textures[20]);
        let title_icon_bounds = [
            35.,
            5.,
            35. + property_title_icon.width as f32,
            5. + property_title_icon.height as f32,
        ];
        property_title_icon.quad(
            [
                [title_icon_bounds[0], title_icon_bounds[1]],
                [title_icon_bounds[0], title_icon_bounds[3]],
                [title_icon_bounds[2], title_icon_bounds[3]],
                [title_icon_bounds[2], title_icon_bounds[1]],
            ],
            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            [0xffffffff; 4],
        );
        // 0x41ee70 selects the mode-5 image from the player's texture set.
        let mut citizen_title_icon = Surface::from_cached_texture(&generic.textures[68]);
        let [width, height] = [
            citizen_title_icon.width as f32,
            citizen_title_icon.height as f32,
        ];
        citizen_title_icon.quad(
            [
                [35., 5.],
                [35., 5. + height],
                [35. + width, 5. + height],
                [35. + width, 5.],
            ],
            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            [0xffffffff; 4],
        );
        // Original533764: P_MAIN_ICON4, texture198, tooltip1148(Locator), event22.
        let mut icon = Surface::from_cached_texture(&generic.textures[198]);
        let [l, t, r, b] = regions[16];
        icon.quad(
            [[l, t], [l, b], [r, b], [r, t]],
            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            [0xffffffff; 4],
        );
        let mut player_icon = Surface::from_cached_texture(&generic.textures[68]);
        let [l, t, r, b] = regions[15];
        player_icon.quad(
            [[l, t], [l, b], [r, b], [r, t]],
            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            [0xffffffff; 4],
        );
        // Original533738: P_MAIN_ICON2, texture66, tooltip1146, event20.
        let mut city_icon = Surface::from_cached_texture(&generic.textures[66]);
        let [l, t, r, b] = regions[14];
        city_icon.quad(
            [[l, t], [l, b], [r, b], [r, t]],
            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            [0xffffffff; 4],
        );
        // Original533774: P_MAIN_ICON5, texture26, tooltip12, event23.
        let mut poll_icon = Surface::from_cached_texture(&generic.textures[26]);
        let [l, t, r, b] = regions[17];
        poll_icon.quad(
            [[l, t], [l, b], [r, b], [r, t]],
            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            [0xffffffff; 4],
        );
        let button = &generic.textures[13];
        if (button.width, button.height)
            != (generic.textures[195].width, generic.textures[195].height)
        {
            return Err("MPP button spacing texture differs from button size".into());
        }
        let city_layout = ui::mpp_modes(regions[9], [button.width, button.height])?;
        let mut city_tab_sizes = [[button.width, button.height], [0; 2], [0; 2]];
        let mut city_button_sizes = city_tab_sizes;
        let mut city_slider_widths = [generic.textures[105].width, 0, 0];
        let mut offer_buttons =
            vec![[76, 78, 77].map(|i| Surface::from_cached_texture(&generic.textures[i]))];
        let mut period_arrows = vec![period_arrow_images(&generic)];
        for (bank, path) in [
            "gamedata2/GenericTextures800/textures.gtd",
            "gamedata2/GenericTextures1024/textures.gtd",
        ]
        .into_iter()
        .enumerate()
        {
            let textures = TextureSet::parse(payload(path)?).map_err(|e| e.to_string())?;
            period_arrows.push(period_arrow_images(&textures));
            offer_buttons
                .push([76, 78, 77].map(|i| Surface::from_cached_texture(&textures.textures[i])));
            city_slider_widths[bank + 1] = textures
                .textures
                .get(105)
                .ok_or("missing city scrollbar image")?
                .width;
            let tab = textures.textures.get(195).ok_or("missing city tab image")?;
            let button = textures.textures.get(13).ok_or("missing city tab button")?;
            city_tab_sizes[bank + 1] = [tab.width, tab.height];
            city_button_sizes[bank + 1] = [button.width, button.height];
        }
        //40a950/41f750: the informational list starts five pixels below
        //the named main window and reserves the indicator image's width.
        let [l, t, r, b] = regions[9];
        let welcome_body_bounds = [
            l,
            (t + 5.).trunc(),
            r - generic.textures[105].width as f32,
            b - 2.,
        ];
        let people_selector = regions[46];
        let city_tabs = std::array::from_fn(|i| {
            let mut icon = Surface::from_cached_texture(&generic.textures[[290, 75, 21, 70][i]]);
            let [l, t, r, b] = city_layout.icons[i];
            icon.quad(
                [[l, t], [l, b], [r, b], [r, t]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [0xffffffff; 4],
            );
            icon
        });
        let locator_tabs = [70, 24, 73].map(|i| Surface::from_cached_texture(&generic.textures[i]));
        let board = openmt2001::board::Board::from_v14(image)?;
        let mut owned_eligible = [false; 52];
        for block in &board.blocks {
            owned_eligible[block.id] = block.flags & 1 == 0 && block.id <= 45;
        }
        let property_tabs =
            [291, 197, 65, 64, 67].map(|i| Surface::from_cached_texture(&generic.textures[i]));
        let mut property_lease_available = [false; 52];
        for block in &board.blocks {
            property_lease_available[block.id] = block.kind != 0;
        }
        let [l, t, r, _] = regions[9];
        let arrow = &generic.textures[97];
        let period_bounds = period_arrow_bounds(regions[9], [arrow.width, arrow.height]);
        //40560c reads the source UI object's originY. This host submits the
        //original frame at origin0, as it does for the named mesh rectangles.
        let amount_bounds = [
            l + 20.,
            100.,
            r - 20.,
            100. + generic.textures[118].height as f32,
        ];
        let sw = generic.textures[118].width as f32;
        let amount_arrow_bounds = [
            [
                amount_bounds[0],
                amount_bounds[1],
                amount_bounds[0] + sw,
                amount_bounds[3],
            ],
            [
                amount_bounds[2] - sw,
                amount_bounds[1],
                amount_bounds[2],
                amount_bounds[3],
            ],
        ];
        let offer_button_bounds = report_text::offer_button_bounds(
            regions[9],
            117.,
            [generic.textures[76].width, generic.textures[76].height],
        );
        let utility_tabs = [291, 301].map(|i| Surface::from_cached_texture(&generic.textures[i]));
        let font_textures = TextureSet::parse(payload("gamedata2/font640/textures.gtd")?)
            .map_err(|e| e.to_string())?;
        let (fonts, tab) = report_text::load_font(&font_textures.textures, |name| {
            fs::read(installer.content_join(name)).map_err(|e| e.to_string())
        })?;
        let property_title_fonts = TextureSet::parse(payload("gamedata2/font640/textures.gtd")?)
            .map_err(|e| e.to_string())?
            .textures[2..4]
            .iter()
            .map(Surface::from_cached_texture)
            .collect();
        let property_title_tab =
            fs::read(installer.content_join("Standard/fonts/tahoma12bldnoantip.tab"))
                .map_err(|e| e.to_string())?;
        let order = image
            .game_data()?
            .get(openmt2001::game_data::presentation::STRATEGIC_SELECTORS)
            .map_err(|e| e.to_string())?
            .business_order;
        validate_order(&order)?;
        let category_centers = board.category_geometry().centers;
        let mut block_labels: [Vec<u8>; 52] = std::array::from_fn(|_| Vec::new());
        for block in &board.blocks {
            block_labels[block.id] = strings
                .get(block.text_id as usize)
                .filter(|s| s.iter().any(|&b| b != 0))
                .map(|s| s.to_vec())
                .unwrap_or_else(|| {
                    block
                        .name
                        .replace('_', " ")
                        .bytes()
                        .map(|b| b.saturating_sub(32))
                        .collect()
                });
        }
        let character_styles = image
            .game_data()?
            .get(openmt2001::game_data::panels::CHARACTER_STYLES)
            .map_err(|e| e.to_string())?;
        let owner_palette = image
            .game_data()?
            .get(openmt2001::game_data::presentation::OWNER_COLORS)
            .map_err(|e| e.to_string())?
            .primary;
        let commodity_order = image
            .game_data()?
            .get(openmt2001::game_data::presentation::STRATEGIC_SELECTORS)
            .map_err(|e| e.to_string())?
            .commodity_order;
        let mut commodity = openmt2001::commodity_script::State::from_v14(image, [0; 5])?;
        let mut runtime = openmt2001::lua4::Runtime::new()?;
        let bindings = openmt2001::commodity_script::Bindings::register(&mut runtime, image, 100)?;
        let source = fs::read(installer.content_join("scripts/DEFAULT/commoditysettings.lua"))
            .map_err(|e| e.to_string())?;
        runtime.execute(
            "Locator default commodity grouping",
            &source,
            &mut |id, args| bindings.handle(id, args, &mut commodity),
        )?;
        let memberships = commodity.memberships;
        let bounds = regions[9];
        let (list, scrollbar) = type_list_layout(bounds, generic.textures[105].width as f32);
        let ownership_tab = fs::read(installer.content_join("Standard/fonts/cust640p.tab"))
            .map_err(|e| e.to_string())?;
        let ownership_fonts = TextureSet::parse(payload("gamedata2/font640/textures.gtd")?)
            .map_err(|e| e.to_string())?
            .textures[..2]
            .iter()
            .map(Surface::from_cached_texture)
            .collect();
        let names = crate::tooltip::board_strings(installer)?;
        let mut ownership_label_widths = [0.; 52];
        let mut short_labels: [Vec<u8>; 52] = std::array::from_fn(|_| Vec::new());
        let mut ownership_report_labels: [Vec<u8>; 52] = std::array::from_fn(|_| Vec::new());
        let mut title_labels: [Vec<u8>; 52] = std::array::from_fn(|_| Vec::new());
        let mut civic_icons = std::array::from_fn(|_| None);
        for block in &board.blocks {
            let name = names
                .get((block.text_id - 2242 + 2) as usize)
                .ok_or("strategic short name missing")?;
            block_labels[block.id] = names
                .get((block.text_id - 2242 + 1) as usize)
                .ok_or("block full name missing")?
                .clone();
            // 40f6c0 uses base+1 for prestige; 40eb70 uses base+2 for
            // ownership. 4922e0 overlays these board rows at2242; table5385a0
            // supplies each base ID. Source row0 is the character map.
            short_labels[block.id] = name.clone();
            ownership_report_labels[block.id] = names
                .get((block.text_id - 2242 + 3) as usize)
                .ok_or("ownership mixed-case block name missing")?
                .clone();
            // 40225c reads the category's base text ID; 402263 adds three
            // for the selected pavement title (MARVIN, not MARVIN GARDENS).
            title_labels[block.id] = names
                .get((block.text_id - 2242 + 4) as usize)
                .ok_or("block uppercase short title missing")?
                .clone();
            civic_icons[block.id] = crate::strategic_labels::icon(image, block.text_id)?.map(|v| {
                (
                    Surface::from_cached_texture(&generic.textures[v.texture]),
                    v.color,
                )
            });
            ownership_label_widths[block.id] = ui::text_width(&ownership_tab, name, 1.)? as f32;
        }
        let ownership_styles: Vec<_> = (0..11)
            .map(|i| crate::ownership_badges::style(image, if i == 10 { None } else { Some(i) }))
            .collect::<Result<_, _>>()?;
        let ownership_icons = std::array::from_fn(|i| {
            Surface::from_cached_texture(&generic.textures[ownership_styles[i].1.unwrap()])
        });
        let mut player_buttons = Vec::new();
        for character in 0..10 {
            let base = character_styles.rows[character].player_button as usize;
            player_buttons.push(std::array::from_fn(|state| {
                Surface::from_cached_texture(&generic.textures[base + state])
            }));
        }
        Ok(Self {
            player_buttons: player_buttons
                .try_into()
                .map_err(|_| "player button count")?,
            ownership_fonts,
            ownership_tab,
            ownership_label_widths,
            short_labels,
            ownership_report_labels,
            civic_icons,
            ownership_styles: ownership_styles.try_into().unwrap(),
            ownership_icons,
            base,
            property_base,
            welcome_body_bounds,
            welcome_version: {
                let [major, minor] = image.release().caption_numbers();
                format!("{major}.{minor}")
            },
            property_title_bounds,
            property_title_action_bounds,
            property_title_text_bounds,
            navigator_title_bounds,
            property_title_icon,
            citizen_title_icon,
            property_title_fonts,
            property_title_tab,
            icon,
            player_icon,
            block_labels,
            title_labels,
            board_currency: names.get(2).ok_or("board currency missing")?.clone(),
            city_icon,
            poll_icon,
            city_tabs,
            locator_tabs,
            owned_eligible,
            utility_tabs,
            property_tabs,
            property_lease_available,
            property_side_icons: [66, 19, 18]
                .map(|i| Surface::from_cached_texture(&generic.textures[i])),
            property_side_bounds: [regions[14], regions[15], regions[16]],
            toolbar_closed_base,
            toolbar_transition_frames,
            // Original mode images[2]=68ae6c => generic17 for blocked(+333).
            toolbar_disabled: Surface::from_cached_texture(&generic.textures[17]),
            offer_buttons: offer_buttons
                .try_into()
                .map_err(|_| "offer button bank count")?,
            display: [640, 480],
            offer_arrows: [118usize, 122].map(|first| {
                [
                    first,
                    first + 2,
                    first + 1,
                    openmt2001::gameplay_values::panels::PROPERTY_AMOUNT_DISABLED_IMAGE,
                ]
                .map(|i| Surface::from_cached_texture(&generic.textures[i]))
            }),
            period_arrows: period_arrows
                .try_into()
                .map_err(|_| "period arrow bank count")?,
            period_bounds,
            amount_arrow_bounds,
            offer_button_bounds,
            rights_button_bounds: report_text::offer_button_bounds(
                regions[9],
                t + 20.,
                [generic.textures[76].width, generic.textures[76].height],
            ),
            rights_fonts: TextureSet::parse(payload("gamedata2/font640/textures.gtd")?)
                .map_err(|e| e.to_string())?
                .textures[..2]
                .iter()
                .map(Surface::from_cached_texture)
                .collect(),
            rights_tab: fs::read(installer.content_join("Standard/fonts/cust640p.tab"))
                .map_err(|e| e.to_string())?,
            offer_button_fonts: TextureSet::parse(payload("gamedata2/font640/textures.gtd")?)
                .map_err(|e| e.to_string())?
                .textures
                .get(4..6)
                .ok_or("missing offer button font2 pages")?
                .iter()
                .map(Surface::from_cached_texture)
                .collect(),
            offer_button_tab: fs::read(
                installer.content_join("Standard/fonts/tahoma11noantip.tab"),
            )
            .map_err(|e| e.to_string())?,
            currency_suffix: names.get(3).and_then(|s| s.first()).copied() != Some(0x4c),
            city_header: city_layout.header,
            city_tab_sizes,
            city_button_sizes,
            city_modes: ui::mpp_modes(regions[9], [button.width, button.height])?,
            city_tab_size: [button.width, button.height],
            city_button_size: [button.width, button.height],
            city_slider_widths,
            city_layout,
            people_selector,
            prestige_star: Surface::from_cached_texture(&generic.textures[109]),
            rights_icon: Surface::from_cached_texture(&generic.textures[91]),
            poll_marker: Surface::from_cached_texture(&generic.textures[92]),
            text_palette: image
                .game_data()?
                .get(openmt2001::game_data::panels::TEXT_PALETTE)
                .map_err(|e| e.to_string())?
                .colors[..18]
                .try_into()
                .map_err(|_| "Locator text color count")?,
            people_palette: image
                .game_data()?
                .get(openmt2001::game_data::presentation::MARKER_COLORS)
                .map_err(|e| e.to_string())?
                .states,
            people_dot: Surface::from_cached_texture(
                &TextureSet::parse(payload("gamedata2/GenericTextures/textures.gtd")?)
                    .map_err(|e| e.to_string())?
                    .textures[14],
            ),
            people_arrows: [97usize, 101].map(|first| {
                [first, first + 2, first + 1]
                    .map(|i| Surface::from_cached_texture(&generic.textures[i]))
            }),
            star_size: [generic.textures[109].width, generic.textures[109].height],
            star_bias: image
                .game_data()?
                .get(openmt2001::game_data::panels::REPORT_ROUNDING)
                .map_err(|e| e.to_string())?
                .bias,
            category_centers,
            tab_backings: std::array::from_fn(|i| {
                Surface::from_cached_texture(&generic.textures[13 + i])
            }),
            strip_tabs: [ui::SELECTED_TAB_IMAGE, ui::TAB_IMAGE]
                .map(|i| Surface::from_cached_texture(&generic.textures[i])),
            main_window: regions[9],
            // Original40d807..40d859: normal191, pressed192, hover193.
            icon_backgrounds: [191, 192, 193]
                .map(|i| Surface::from_cached_texture(&generic.textures[i])),
            // 40d807..40d859 also installs GenericTextures194 as the
            // toggled image (+310), separate from the pressed image192.
            city_icon_backgrounds: [191, 192, 193, 194]
                .map(|i| Surface::from_cached_texture(&generic.textures[i])),
            fonts,
            tab,
            strings: strings.iter().map(|s| s.to_vec()).collect(),
            citizen_business_labels: (0..45)
                .map(|i| image.text_id(TextEntry::BusinessName(i)))
                .collect::<Result<Vec<_>, String>>()?
                .try_into()
                .unwrap(),
            order,
            owner_palette,
            commodity_order,
            memberships,
            bounds,
            report_bounds: [openmt2001::ui_mesh::parent_bounds(&panel_mesh, 9)?, strip],
            list,
            scrollbar,
            scrollbar_textures: [105, 93].map(|first| {
                std::array::from_fn(|phase| {
                    Surface::from_cached_texture(&generic.textures[first + phase])
                })
            }),
        })
    }
    pub fn update_city_header(&mut self, display: [u32; 2]) -> bool {
        if display.contains(&0) {
            return false;
        }
        let size = ui::city_tab_dimensions(self.city_tab_sizes, display);
        let button_size = ui::city_tab_dimensions(self.city_button_sizes, display);
        let header = ui::city_header(
            self.main_window,
            self.city_tab_sizes.map(|size| size[1]),
            display,
        );
        let mut changed = self.city_header != header || self.display != display;
        self.city_header = header;
        self.display = display;
        if (size != self.city_tab_size || button_size != self.city_button_size)
            && let Ok(modes) = ui::mpp_modes_with_spacing(self.main_window, size, button_size)
        {
            self.city_modes = modes;
            self.city_tab_size = size;
            self.city_button_size = button_size;
            changed = true;
        }
        let (bank, divisor) = ui::resolution_bank(display);
        let arrow = &self.period_arrows[bank][0][0];
        self.period_bounds = period_arrow_bounds(
            self.bounds,
            [
                arrow.width * 640 / divisor[0],
                arrow.height * 480 / divisor[1],
            ],
        );
        let image = &self.offer_buttons[bank][0];
        // 405d72..405e4a and 406030..406105 use the active image bank,
        // integer 432ff0/433010 dimensions, then integer half-width centring.
        let size = [
            image.width * 640 / divisor[0],
            image.height * 480 / divisor[1],
        ];
        self.offer_button_bounds = report_text::offer_button_bounds(self.bounds, 117., size);
        self.rights_button_bounds =
            report_text::offer_button_bounds(self.bounds, self.bounds[1] + 20., size);
        changed
    }
    fn city_bar_title(&self, fonts: &mut [Surface], encoded: &[u8]) -> Result<(), String> {
        ui::text_widget_style4(
            fonts,
            &self.tab,
            encoded,
            self.city_header,
            self.text_palette[16],
        )
    }
    /// 40dfd3..40e167: arrows on P_MAIN_MODE_BACKING2 at top + 21.
    fn people_arrow_bounds(&self, right: bool) -> [f32; 4] {
        let [l, t, r, _] = self.people_selector;
        let texture = &self.people_arrows[usize::from(right)][0];
        let x = if right { r - texture.width as f32 } else { l };
        [
            x,
            t + 21.,
            x + texture.width as f32,
            t + 21. + texture.height as f32,
        ]
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn block_panel(
        &self,
        renderer: &Renderer,
        report: &crate::block_information::Report,
        category: usize,
    ) -> Result<(PreparedScene, [f32; 4]), String> {
        self.property_panel(
            renderer,
            report,
            category,
            &crate::utility_report::View::default(),
        )
    }
    /// The caption in the green title bar under a panel's tab row. The block
    /// panel's parent+0x4b8 text (0x41dcf0: created at 0x41e699, font 3 at
    /// 0x41e6b3, 0x440650 style 4 at 0x41e6e1) and the city window's +0x394
    /// text (0x40d080: style 4 at 0x40dbf7) are both centred on both axes.
    /// The business panel draws the block panel's control the same way.
    fn bar_title(&self, fonts: &mut [Surface], encoded: &[u8]) -> Result<(), String> {
        ui::text_widget_style4(
            fonts,
            &self.tab,
            encoded,
            self.city_layout.header,
            self.text_palette[16],
        )
    }
    pub fn utility_pointer(
        &self,
        state: &mut crate::utility_report::View,
        point: Option<[i32; 2]>,
    ) {
        state.pointer(point, &self.city_layout.buttons);
    }
    /// Native LandRent widget32 owns its linked-business children; successful
    /// linked navigation emits hyperlink6 rather than the parent group.
    pub fn property_tutorial_control_at(
        &self,
        state: &crate::utility_report::View,
        point: Option<[i32; 2]>,
        report: &crate::block_information::Report,
        category: usize,
    ) -> Option<u32> {
        let [x, y] = point?.map(|v| v as f32 * 0.5);
        if let Some(control) = self.property_control_at(state, [x, y], report, category) {
            // Original 4055f0/4060ea constructs the centered texture76,
            // caption53 rights child at [[main+390]+4]. 41ffea routes that
            // child through 4050d0 and then publishes tutorial event91.
            if control == 102 {
                return Some(91);
            }
            return (control < 100).then_some(control);
        }
        if state.property_offer_open() || state.property_rights_open() {
            return None;
        }
        if let Some(tab) = self
            .city_layout
            .buttons
            .iter()
            .take(self.property_tab_count(report, category))
            .position(|&[l, t, r, b]| x >= l && x <= r && y >= t && y <= b)
        {
            return Some(15 + tab as u32);
        }
        let top = self.bounds[1] + 43.;
        if state.details
            && report.categories[category].is_some()
            && x >= self.bounds[0]
            && x <= self.bounds[2]
            && y >= top
            && y < self.bounds[3] - 5.
            && matches!(
                report.land_rent[category]
                    .get(state.scroll + ((y - top) / report_text::ROW_PITCH) as usize),
                Some(crate::block_information::land_rent::Row::Business(_))
            )
        {
            return Some(32);
        }
        None
    }
    /// 4024b0 installs the fixed 533254 caption IDs on the block tabs.
    /// Row1161 includes both prices; ownership never changes this caption.
    pub fn property_tab_tooltip_at(
        &self,
        state: &crate::utility_report::View,
        point: [i32; 2],
        report: &crate::block_information::Report,
        category: usize,
    ) -> Option<(usize, u32)> {
        if state.property_offer_open() || state.property_rights_open() {
            return None;
        }
        // Special-property tab2 has its own classification-dependent caption.
        // Do not substitute an ordinary Land Rent caption for that control.
        let count = self.property_tab_count(report, category);
        let (index, ordinary) =
            crate::tooltip::block_tab_at(&self.city_layout.buttons, count, point)?;
        let identifier = if index == 1 && report.categories[category].is_none() {
            if let Some(utility) = report
                .utility_categories
                .iter()
                .position(|&id| id == category)
            {
                1806 + utility as u32
            } else if report.railroad_categories.contains(&category) {
                1813
            } else {
                return None;
            }
        } else {
            ordinary
        };
        Some((index, identifier))
    }
    fn property_report_layout(
        &self,
        state: &crate::utility_report::View,
        report: &crate::block_information::Report,
        category: usize,
    ) -> Option<crate::utility_report::property_scroll::Layout> {
        if state.property_offer_open()
            || state.property_rights_open()
            || !report.categories.get(category).is_some_and(Option::is_some)
            || !matches!(state.property_tab, 1..=4)
        {
            return None;
        }
        let count = if state.property_tab == 1 {
            report.land_rent[category].len()
        } else {
            let previous = if state.property_tab == 2 {
                state.previous_profit
            } else {
                state.previous_efficiency
            };
            let rows = report
                .businesses
                .as_ref()?
                .rows(category, state.property_tab, previous);
            if matches!(rows, [crate::block_information::business::Row::Empty]) {
                return None;
            }
            rows.len()
        };
        Some(crate::utility_report::property_scroll::Layout::new(
            self.bounds,
            self.scrollbar[2] - self.scrollbar[0],
            matches!(state.property_tab, 2 | 3),
            count,
        ))
    }
    fn property_report_scrollbar(
        &self,
        surfaces: &mut Vec<Surface>,
        state: &crate::utility_report::View,
        layout: crate::utility_report::property_scroll::Layout,
    ) {
        use crate::utility_report::property_scroll::Control;
        // 4326d0 disables short reports. At exactly one full viewport the
        // native extent is one, though the list offset remains zero.
        let action = |control| match control {
            Some(Control::Up) => Some(Action::Scroll(-1)),
            Some(Control::Down) => Some(Action::Scroll(1)),
            Some(Control::Track) => Some(Action::ScrollTrack),
            None => None,
        };
        let extent = layout.extent() as usize;
        let layout = navigator_report::Layout {
            list: report_text::Layout {
                bounds: layout.list,
            },
            scrollbar: layout.scrollbar,
        };
        // Reuse the native arrow textures and slider primitives. The generic
        // list painter includes the rich-list terminal slot in its extent.
        surfaces.extend(
            self.navigator_list().paint_scrollbar(
                Surface::solid(),
                &layout,
                layout
                    .list
                    .visible_rows()
                    .saturating_add(extent)
                    .saturating_sub(1),
                state.scroll,
                action(state.report_scroll.hover),
                action(state.report_scroll.pressed),
            ),
        );
    }
    fn property_control_at(
        &self,
        state: &crate::utility_report::View,
        point: [f32; 2],
        report: &crate::block_information::Report,
        category: usize,
    ) -> Option<u32> {
        let hit = |[l, t, r, b]: [f32; 4]| {
            point[0] >= l && point[0] <= r && point[1] >= t && point[1] <= b
        };
        // Parent title remains active over all property reports/submodes.
        // 41fe6f..41fe8c routes this child directly to 404460, with no
        // side-button or tutorial control event.
        if let Some(control) = property_title_control(self.property_title_action_bounds, point) {
            return Some(control);
        }
        for (index, bounds) in self.property_side_bounds.iter().enumerate() {
            if hit(*bounds)
                && report.side_controls(category, self.property_lease_available[category])[index]
            {
                return Some(9 + index as u32);
            }
        }
        if state.property_rights_open() {
            return state
                .property_rights_state()
                .filter(|i| i.activate_visible)
                .and_then(|_| hit(self.rights_button_bounds).then_some(102));
        }
        if state.property_offer_open() {
            let panel = &state.property_panel_state()?.panel;
            if panel.visible != 1 || !report.lease_available[category] {
                return None;
            }
            if panel.action_visible != 0 && hit(self.offer_button_bounds) {
                return Some(35);
            }
            if panel.amount_visible != 0 {
                return self
                    .amount_arrow_bounds
                    .iter()
                    .position(|&b| hit(b))
                    .map(|i| 100 + i as u32)
                    .filter(|&control| state.property_control_enabled(control));
            }
        } else if matches!(state.property_tab, 2 | 3)
            && report.businesses.as_ref().is_some_and(|b| {
                !matches!(
                    b.rows(category, state.property_tab, false),
                    [crate::block_information::business::Row::Empty]
                )
            })
        {
            return self
                .period_bounds
                .iter()
                .position(|&b| hit(b))
                .map(|i| 33 + i as u32);
        }
        None
    }
    /// The utility/railroad and ordinary block children use the same widget
    /// cursor as the City View controls. Query existing admission only.
    pub fn property_cursor_hover(
        &self,
        state: &crate::utility_report::View,
        point: Option<[i32; 2]>,
        report: &crate::block_information::Report,
        category: usize,
    ) -> bool {
        let Some(p) = point.map(|p| p.map(|v| v as f32 * 0.5)) else {
            return false;
        };
        self.property_report_layout(state, report, category)
            .is_some_and(|layout| layout.hit(p).is_some())
            || self
                .property_control_at(state, p, report, category)
                .is_some()
            || !state.property_offer_open()
                && !state.property_rights_open()
                && self
                    .city_layout
                    .buttons
                    .iter()
                    .take(self.property_tab_count(report, category))
                    .any(|bounds| crate::cursor::control_hover(*bounds, Some(p)))
    }
    pub fn property_scroll_pointer(
        &self,
        state: &mut crate::utility_report::View,
        point: Option<[i32; 2]>,
        report: &crate::block_information::Report,
        category: usize,
    ) {
        let before = (
            state.scroll,
            state.report_scroll.hover,
            state.report_scroll.pressed,
        );
        let layout = self.property_report_layout(state, report, category);
        state.report_scroll.pointer(
            layout,
            state.property_tab,
            point.map(|p| p.map(|v| v as f32 * 0.5)),
            &mut state.scroll,
        );
        state.dirty |= before
            != (
                state.scroll,
                state.report_scroll.hover,
                state.report_scroll.pressed,
            );
    }
    /// One property pointer route serves production and original tutorial tests.
    pub fn property_pointer(
        &self,
        state: &mut crate::utility_report::View,
        point: Option<[i32; 2]>,
        report: &crate::block_information::Report,
        category: usize,
    ) {
        state.property_tab_count = self.property_tab_count(report, category);
        state.pointer(
            if state.property_offer_open() || state.property_rights_open() {
                None
            } else {
                point
            },
            &self.city_layout.buttons,
        );
        self.property_scroll_pointer(state, point, report, category);
        let control = point
            .map(|p| p.map(|v| v as f32 * 0.5))
            .and_then(|p| self.property_control_at(state, p, report, category));
        let previous = if state.property_tab == 2 {
            state.previous_profit
        } else {
            state.previous_efficiency
        };
        let hover = point.and_then(|p| {
            if state.property_offer_open()
                || state.property_rights_open()
                || control.is_some()
                || state.report_scroll.hover.is_some()
                || state.report_scroll.pressed.is_some()
            {
                return None;
            }
            let [x, y] = p.map(|v| v as f32 * 0.5);
            let top = self.bounds[1]
                + if matches!(state.property_tab, 2 | 3) {
                    63.
                } else {
                    43.
                };
            let right = self
                .property_report_layout(state, report, category)
                .map_or(self.bounds[2], |layout| layout.list[2]);
            if x < self.bounds[0] || x > right || y < top || y >= self.bounds[3] - 5. {
                return None;
            }
            let row = state.scroll + ((y - top) / report_text::ROW_PITCH) as usize;
            if state.property_tab == 1 && report.categories[category].is_some() {
                if let Some(crate::block_information::land_rent::Row::Business(b)) =
                    report.land_rent[category].get(row)
                {
                    return Some(b.slot);
                }
            } else if let Some(rows) = report
                .businesses
                .as_ref()
                .map(|b| b.rows(category, state.property_tab, previous))
                && let Some(crate::block_information::business::Row::Business { slot, .. }) =
                    rows.get(row)
            {
                return Some(*slot);
            }
            None
        });
        state.dirty |= state.row_hover != hover;
        state.row_hover = hover;
        state.property_control_pointer(control);
    }
    fn property_tab_count(
        &self,
        report: &crate::block_information::Report,
        category: usize,
    ) -> usize {
        if !self.property_lease_available[category] {
            1
        } else if report.categories[category].is_some() {
            5
        } else {
            2
        }
    }
    /// Original40a850 enters mode0 whenever the city has no selection.
    pub fn welcome_panel(&self, renderer: &Renderer) -> Result<(PreparedScene, [f32; 4]), String> {
        let surfaces = self.welcome_surfaces()?;
        let draws = surfaces.iter().map(Surface::draw).collect::<Vec<_>>();
        Ok((
            renderer.prepare(
                &draws,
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
            )?,
            [0., 0., 196., 320.],
        ))
    }
    /// The packed version caption supplies the localized label and token; the
    /// number is the one of the player's own release (`Release::caption_numbers`).
    fn welcome_version_line(&self) -> Result<Vec<u8>, String> {
        let version = &self.strings[1419];
        let token = [b'%' - 32, b'f' - 32];
        let at = version
            .windows(2)
            .position(|s| s == token)
            .ok_or("welcome version substitution missing")?;
        let mut line = version[..at].to_vec();
        line.extend(self.welcome_version.bytes().map(|b| b - 32));
        line.extend_from_slice(&version[at + 2..]);
        Ok(line)
    }
    fn welcome_surfaces(&self) -> Result<Vec<Surface>, String> {
        let mut surfaces = self.base.clone();
        // Mode0 shows the same block icon as mode1 beside the title area
        // (41edb0). 40a850 queues a title string into that area, but the
        // original v1.4 under Wine draws nothing there for this mode (icon
        // only), so no title text is drawn.
        surfaces.push(self.property_title_icon.clone());
        let mut body = self.fonts.clone();
        let version_text = self.welcome_version_line()?;
        let [l, mut y, r, b] = self.welcome_body_bounds;
        // 0x41f895..0x41f8ee gives the font3 list style0 a three-unit Y
        // inset and a two-unit line gap. 0x4406a0 adds its nine-unit W height:
        // 11 UI units per row (17.6 pixels at 1024x768).
        y += 3.;
        //40a850 appends game name, version, a blank row, then instructions.
        for text in [
            &self.strings[1418][..],
            &version_text,
            &[0],
            &self.strings[1420],
        ] {
            let (offsets, wrapped) = openmt2001::prompt_queue::wrap_with_gap(
                &self.tab,
                text,
                (r - l).trunc() as i32,
                -1,
            )?;
            for row in offsets.windows(2) {
                let end = row[1].saturating_sub(1).min(wrapped.len());
                ui::text_widget_style0(
                    &mut body,
                    &self.tab,
                    &wrapped[row[0].min(end)..end],
                    [l, y, r, b],
                    self.text_palette[0],
                )?;
                y += report_text::ROW_PITCH;
            }
        }
        surfaces.extend(body);
        Ok(surfaces)
    }
    pub fn property_panel(
        &self,
        renderer: &Renderer,
        report: &crate::block_information::Report,
        category: usize,
        state: &crate::utility_report::View,
    ) -> Result<(PreparedScene, [f32; 4]), String> {
        self.property_panel_content(renderer, report, category, state, true)
    }
    /// Only ordinary selected-block mode opts into independent side presentation.
    pub fn ordinary_property_body(
        &self,
        renderer: &Renderer,
        report: &crate::block_information::Report,
        category: usize,
        state: &crate::utility_report::View,
    ) -> Result<(PreparedScene, [f32; 4]), String> {
        if !report.categories.get(category).is_some_and(Option::is_some) {
            return Err("ordinary toolbar body requires ordinary category".into());
        }
        self.property_panel_content(renderer, report, category, state, false)
    }
    fn property_panel_content(
        &self,
        renderer: &Renderer,
        report: &crate::block_information::Report,
        category: usize,
        state: &crate::utility_report::View,
        include_sides: bool,
    ) -> Result<(PreparedScene, [f32; 4]), String> {
        if let Some(utility) = report
            .utility_categories
            .iter()
            .position(|&id| id == category)
        {
            return self.income_panel(renderer, report, utility, state, false);
        }
        if report.railroads.is_some()
            && let Some(station) = report
                .railroad_categories
                .iter()
                .position(|&id| id == category)
        {
            return self.income_panel(renderer, report, station, state, true);
        }
        let rows = report
            .categories
            .get(category)
            .and_then(Option::as_ref)
            .ok_or("ordinary block report missing")?;
        let mut surfaces = self.property_background(report.title_colors[category]);
        let mut fonts = self.fonts.clone();
        let mut title_font = self.property_title_fonts.clone();
        let mut body = if state.property_offer_open() || state.property_rights_open() {
            self.ownership_fonts.clone()
        } else {
            self.fonts.clone()
        };
        if include_sides {
            self.property_side_buttons(&mut surfaces, state, report, category);
        }
        if !state.property_offer_open() && !state.property_rights_open() {
            self.property_buttons(
                &mut surfaces,
                &self.property_tabs[..self.property_tab_count(report, category)],
                state,
            );
        }
        // 405744..4057b3 configures the shared font3 list; 430480 selects
        // palette9 for its right-aligned values.
        ui::text_widget_style4(
            &mut title_font,
            &self.property_title_tab,
            &self.title_labels[category],
            self.property_title_text_bounds,
            self.text_palette[0],
        )?;
        if !state.property_offer_open() && !state.property_rights_open() {
            let mut section = Surface::solid();
            section.rect(self.city_layout.header, [self.text_palette[17]; 4]);
            surfaces.push(section);
            self.bar_title(
                &mut fonts,
                &self.strings[match state.property_tab {
                    1 => 1402,
                    2 => 1403,
                    3 => 1404,
                    4 => 1405,
                    _ => 28,
                }],
            )?;
        }
        if state.property_rights_open() {
            self.rights_rows(&mut surfaces, &mut fonts, state)?;
        } else if state.property_offer_open() {
            self.offer_rows(
                &mut surfaces,
                &mut fonts,
                &mut body,
                report,
                category,
                state,
            )?;
        } else if state.property_tab == 1 {
            self.land_rent_rows(&mut surfaces, &mut body, report, category, state)?;
        } else if matches!(state.property_tab, 2..=4) {
            self.business_rows(&mut surfaces, &mut body, report, category, state)?;
        } else {
            let layout = report_text::Layout {
                bounds: [
                    self.bounds[0],
                    self.bounds[1] + 40.,
                    self.bounds[2] - 1.,
                    self.bounds[3],
                ],
            };
            let mut line = 0;
            for row in rows {
                let text = if let Some(value) = &row.value {
                    match value {
                        crate::block_information::Value::Label(n) => {
                            self.strings[*n as usize].clone()
                        }
                        crate::block_information::Value::Number(n) => {
                            n.to_string().bytes().map(|b| b - 32).collect()
                        }
                        crate::block_information::Value::Owner(n) => report
                            .names
                            .get(*n as usize - 1)
                            .ok_or("block landlord missing")?
                            .clone(),
                    }
                } else {
                    Vec::new()
                };
                line += report_text::paint_information_pair(
                    &mut body,
                    &self.tab,
                    &layout,
                    line,
                    [&self.strings[row.heading as usize], &text],
                    &self.text_palette,
                )?;
            }
        }
        surfaces.extend(fonts);
        surfaces.extend(title_font);
        surfaces.extend(body);
        self.selection_status(&mut surfaces, state)?;
        let draws = surfaces.iter().map(Surface::draw).collect::<Vec<_>>();
        Ok((
            renderer.prepare(
                &draws,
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
            )?,
            [0., 0., 196., 320.],
        ))
    }
    /// Page+0xc4 (405f7d): font3, style0, the same rectangle as the rights
    /// explanation. Its contents are refreshed by 41ed10 -> 405540.
    fn selection_status(
        &self,
        surfaces: &mut Vec<Surface>,
        state: &crate::utility_report::View,
    ) -> Result<(), String> {
        let mut fonts = self.fonts.clone();
        if report_text::paint_selection_status(
            &mut fonts,
            &self.tab,
            self.bounds,
            &self.strings,
            state,
            self.text_palette[0],
        )? > 0
        {
            surfaces.extend(fonts);
        }
        Ok(())
    }
    pub fn land_rent_pointer(
        &self,
        state: &mut crate::utility_report::View,
        point: Option<[i32; 2]>,
        report: &crate::block_information::Report,
        category: usize,
    ) {
        self.property_pointer(state, point, report, category);
    }
    pub fn land_rent_visible_rows(&self) -> usize {
        report_text::Layout {
            bounds: [
                self.bounds[0],
                self.bounds[1] + 40.,
                self.bounds[2] - 2.,
                self.bounds[3],
            ],
        }
        .visible_rows()
    }
    fn land_rent_rows(
        &self,
        surfaces: &mut Vec<Surface>,
        fonts: &mut [Surface],
        report: &crate::block_information::Report,
        category: usize,
        state: &crate::utility_report::View,
    ) -> Result<(), String> {
        use crate::block_information::land_rent::Row;
        let report_layout = self
            .property_report_layout(state, report, category)
            .unwrap();
        self.property_report_scrollbar(surfaces, state, report_layout);
        let layout = report_text::Layout {
            bounds: report_layout.list,
        };
        let encoded = |s: &str| s.bytes().map(|b| b - 32).collect::<Vec<_>>();
        let money = |amount: f32| -> Result<Vec<u8>, String> {
            let mut b = self.board_currency.clone();
            b.extend(encoded(&ui::decimal2(amount)?));
            Ok(b)
        };
        for (i, row) in report.land_rent[category]
            .iter()
            .skip(state.scroll)
            .take(layout.visible_rows())
            .enumerate()
        {
            let mut heading = false;
            let mut rule = false;
            let (label, value) = match row {
                Row::Blank => continue,
                Row::Heading { owner, landlord } => {
                    heading = true;
                    let name = if *owner == 0 {
                        self.strings[1116].clone()
                    } else {
                        report.names[usize::from(*owner) - 1].clone()
                    };
                    let text = if *landlord {
                        let mut template =
                            self.strings[if *owner == 0 { 1389 } else { 1388 }].clone();
                        let token = encoded(if *owner == 0 { "%i" } else { "%s" });
                        if let Some(at) = template.windows(2).position(|w| w == token) {
                            template.splice(at..at + 2, name);
                        }
                        template
                    } else {
                        name
                    };
                    (text, Vec::new())
                }
                Row::Amount {
                    label,
                    value,
                    rule: r,
                    heading: h,
                } => {
                    rule = *r;
                    heading = *h;
                    (self.strings[*label as usize].clone(), money(*value)?)
                }
                Row::Business(b) => (
                    self.strings[b.label as usize].clone(),
                    ui::integer_money(
                        i32::from(b.rent),
                        &self.board_currency,
                        self.currency_suffix,
                    ),
                ),
            };
            let mut decoration = Surface::solid();
            if heading {
                decoration.rect(layout.heading(i), [0xff01762f; 4]);
            }
            if rule {
                layout.paint_subtotal_rule(&mut decoration, i);
            }
            surfaces.push(decoration);
            report_text::paint_linked_pair(
                fonts,
                &self.tab,
                &layout,
                i,
                [&label, &value],
                [
                    self.text_palette[if heading {
                        16
                    } else if matches!(row, Row::Business(_)) {
                        9
                    } else {
                        0
                    }],
                    self.text_palette[report_text::VALUE_PALETTE],
                ],
            )?;
        }
        Ok(())
    }
    fn tab_backing(&self, state: ui::TabState) -> Surface {
        self.tab_backings[state.backing_image() - 13].clone()
    }
    /// The grey tab strip behind a tab row. The city panel's pages draw it
    /// with 0x412660; the block and building panels with 0x41f990, which also
    /// lays the translucent band under it.
    fn city_tab_icon(&self, index: usize) -> Surface {
        let mut icon = self.city_tabs[index].clone();
        // Loaded icons already contain the original 640-bank quad. Replace
        // its geometry when placing the icon in the current resolution bank.
        icon.vertices.clear();
        icon.alpha.clear();
        let [l, t, r, b] = self.city_modes.icons[index];
        icon.quad(
            [[l, t], [l, b], [r, b], [r, t]],
            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            [0xffffffff; 4],
        );
        icon
    }
    fn city_tab_strip(&self, count: usize, selected: Option<usize>, band: bool) -> Vec<Surface> {
        ui::tab_strip_surfaces_sized(
            &self.strip_tabs,
            self.main_window,
            self.city_tab_size,
            count,
            selected,
            band,
        )
    }
    fn tab_strip(&self, count: usize, selected: Option<usize>, band: bool) -> Vec<Surface> {
        ui::tab_strip_surfaces(&self.strip_tabs, self.main_window, count, selected, band)
    }
    fn property_buttons(
        &self,
        surfaces: &mut Vec<Surface>,
        icons: &[Surface],
        state: &crate::utility_report::View,
    ) {
        // 0x401250 draws the strip with 0x41f990 for the tab count in use.
        surfaces.extend(self.tab_strip(icons.len(), Some(state.property_tab), true));
        for (i, icon) in icons.iter().enumerate() {
            let selected = state.property_tab == i;
            let mut background = self.tab_backing(ui::TabState::of(
                selected,
                false,
                state.pressed == Some(i),
                state.hover == Some(i),
            ));
            let [l, t, r, b] = self.city_layout.buttons[i];
            background.quad(
                [[l, t], [l, b], [r, b], [r, t]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [0xffffffff; 4],
            );
            surfaces.push(background);
            let mut icon = icon.clone();
            let [l, t, r, b] =
                ui::mpp_icon(self.city_layout.buttons[i]).expect("validated property tab bounds");
            icon.quad(
                [[l, t], [l, b], [r, b], [r, t]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [0xffffffff; 4],
            );
            surfaces.push(icon);
        }
    }
    fn control_surface<const N: usize>(
        &self,
        surfaces: &mut Vec<Surface>,
        source: &[Surface; N],
        state: &crate::utility_report::View,
        control: u32,
        bounds: [f32; 4],
        selected: bool,
    ) {
        let index = if !state.property_control_enabled(control) {
            3
        } else if selected || state.property_control_selected(control) {
            1
        } else if state.property_control_hover == Some(control) {
            2
        } else {
            0
        };
        let mut surface = source[index].clone();
        let [l, t, r, b] = bounds;
        surface.quad(
            [[l, t], [l, b], [r, b], [r, t]],
            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            [0xffffffff; 4],
        );
        surfaces.push(surface);
    }
    pub fn ordinary_toolbar_bounds(&self) -> [[f32; 4]; 3] {
        self.property_side_bounds
    }
    pub fn ordinary_toolbar_policy(
        &self,
        report: &crate::block_information::Report,
        category: usize,
        shown: bool,
        build_allowed: bool,
        tutorial_allowed: [bool; 3],
    ) -> toolbar_collapse::Policy {
        toolbar_collapse::Policy {
            category,
            shown,
            nonzero_kind: self.property_lease_available[category],
            lease_available: report.lease_available[category],
            build_allowed,
            tutorial_allowed,
        }
    }
    /// Remove only side-control admission. All existing BODY branches remain.
    pub fn ordinary_body_pointer(
        &self,
        state: &mut crate::utility_report::View,
        point: Option<[i32; 2]>,
        report: &crate::block_information::Report,
        category: usize,
    ) {
        self.property_pointer(state, point, report, category);
        if state
            .property_control_hover
            .is_some_and(|id| (9..=11).contains(&id))
        {
            state.property_control_pointer(None);
        }
    }
    pub fn ordinary_body_tutorial_at(
        &self,
        state: &crate::utility_report::View,
        point: Option<[i32; 2]>,
        report: &crate::block_information::Report,
        category: usize,
    ) -> Option<u32> {
        self.property_tutorial_control_at(state, point, report, category)
            .filter(|id| !(9..=11).contains(id))
    }
    fn toolbar_surfaces(
        &self,
        policy: toolbar_collapse::Policy,
        input: &toolbar_collapse::Input,
        state: &crate::utility_report::View,
        body_open: bool,
    ) -> Vec<Surface> {
        use toolbar_collapse::Action;
        if !policy.shown {
            return Vec::new();
        }
        let mut surfaces = if body_open {
            Vec::new()
        } else {
            self.toolbar_closed_base.clone()
        };
        for action in Action::ALL {
            if !policy.visible(action) {
                continue;
            }
            let i = action.index();
            let selected = body_open
                && match action {
                    Action::Info => !state.property_offer_open() && !state.property_rights_open(),
                    Action::Lease => state.property_offer_open(),
                    Action::Build => false,
                };
            let mut backing = match input.backing(policy, action, selected) {
                toolbar_collapse::Backing::Disabled => self.toolbar_disabled.clone(),
                toolbar_collapse::Backing::Normal => self.icon_backgrounds[0].clone(),
                toolbar_collapse::Backing::Selected => self.icon_backgrounds[1].clone(),
                toolbar_collapse::Backing::Hover => self.icon_backgrounds[2].clone(),
            };
            let [l, t, r, b] = self.property_side_bounds[i];
            backing.quad(
                [[l, t], [l, b], [r, b], [r, t]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [0xffffffff; 4],
            );
            surfaces.push(backing);
            let mut icon = self.property_side_icons[i].clone();
            icon.quad(
                [[l, t], [l, b], [r, b], [r, t]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [0xffffffff; 4],
            );
            surfaces.push(icon);
        }
        surfaces
    }
    pub fn ordinary_toolbar_scene(
        &self,
        renderer: &Renderer,
        policy: toolbar_collapse::Policy,
        input: &toolbar_collapse::Input,
        state: &crate::utility_report::View,
        body_open: bool,
    ) -> Result<PreparedScene, String> {
        self.ordinary_toolbar_frame_scene(renderer, policy, input, state, (!body_open).then_some(0))
    }
    pub fn ordinary_toolbar_cache_key(
        &self,
        policy: toolbar_collapse::Policy,
        input: &toolbar_collapse::Input,
        state: &crate::utility_report::View,
        transition_frame: Option<usize>,
    ) -> (bool, Option<usize>, [Option<toolbar_collapse::Backing>; 3]) {
        use toolbar_collapse::Action;
        if !policy.shown {
            return (false, transition_frame, [None; 3]);
        }
        let body_open = transition_frame.is_none();
        let backings = std::array::from_fn(|i| {
            let action = Action::ALL[i];
            if !policy.visible(action) {
                return None;
            }
            let selected = body_open
                && match action {
                    Action::Info => !state.property_offer_open() && !state.property_rights_open(),
                    Action::Lease => state.property_offer_open(),
                    Action::Build => false,
                };
            Some(input.backing(policy, action, selected))
        });
        (true, transition_frame, backings)
    }
    pub fn ordinary_toolbar_frame_scene(
        &self,
        renderer: &Renderer,
        policy: toolbar_collapse::Policy,
        input: &toolbar_collapse::Input,
        state: &crate::utility_report::View,
        transition_frame: Option<usize>,
    ) -> Result<PreparedScene, String> {
        let mut surfaces = self.toolbar_surfaces(policy, input, state, transition_frame.is_none());
        if let Some(frame) = transition_frame
            && policy.shown
        {
            surfaces.splice(
                ..self.toolbar_closed_base.len(),
                self.main_frame_surfaces(frame).iter().cloned(),
            );
        }
        self.prepare_toolbar_surfaces(renderer, &surfaces)
    }
    fn main_frame_surfaces(&self, frame: usize) -> &[Surface] {
        frame
            .checked_sub(1)
            .and_then(|i| self.toolbar_transition_frames.get(i))
            .unwrap_or(&self.toolbar_closed_base)
    }
    pub fn ordinary_transition_scene(
        &self,
        renderer: &Renderer,
        frame: usize,
    ) -> Result<PreparedScene, String> {
        self.prepare_toolbar_surfaces(renderer, self.main_frame_surfaces(frame))
    }
    fn prepare_toolbar_surfaces(
        &self,
        renderer: &Renderer,
        surfaces: &[Surface],
    ) -> Result<PreparedScene, String> {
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
    fn property_side_buttons(
        &self,
        surfaces: &mut Vec<Surface>,
        state: &crate::utility_report::View,
        report: &crate::block_information::Report,
        category: usize,
    ) {
        for index in 0..3 {
            if !report.side_controls(category, self.property_lease_available[category])[index] {
                continue;
            }
            let selected = match index {
                0 => !state.property_offer_open() && !state.property_rights_open(),
                1 => state.property_offer_open(),
                _ => state.property_rights_open(),
            };
            self.control_surface(
                surfaces,
                &self.icon_backgrounds,
                state,
                9 + index as u32,
                self.property_side_bounds[index],
                selected,
            );
            let mut icon = self.property_side_icons[index].clone();
            let [l, t, r, b] = self.property_side_bounds[index];
            icon.quad(
                [[l, t], [l, b], [r, b], [r, t]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [0xffffffff; 4],
            );
            surfaces.push(icon);
        }
    }
    fn money(&self, amount: f32) -> Result<Vec<u8>, String> {
        let digits = ui::decimal2(amount)?;
        let mut result = Vec::new();
        if amount < 0. {
            result.push(b'-' - 32);
        }
        if !self.currency_suffix {
            result.extend(&self.board_currency);
        }
        result.extend(digits.trim_start_matches('-').bytes().map(|b| b - 32));
        if self.currency_suffix {
            result.extend(&self.board_currency);
        }
        Ok(result)
    }
    fn offer_rows(
        &self,
        surfaces: &mut Vec<Surface>,
        fonts: &mut [Surface],
        body: &mut [Surface],
        report: &crate::block_information::Report,
        category: usize,
        state: &crate::utility_report::View,
    ) -> Result<(), String> {
        let Some(inspection) = state.property_panel_state() else {
            return Ok(());
        };
        let panel = &inspection.panel;
        if !report.lease_available[category] {
            ui::text_fit(
                body,
                &self.ownership_tab,
                &self.strings[58],
                [self.bounds[0] + 4., 40., self.bounds[2] - 4., 60.],
                false,
                self.text_palette[0],
            )?;
            return Ok(());
        }
        let owner = report.owners[category];
        let owner_name = if owner == 0 {
            self.strings[1116].clone()
        } else {
            report.names[usize::from(owner) - 1].clone()
        };
        // Font3 titles in 440540's default colour; the third label heads the
        // amount and has no value.
        let page = report_text::LeasePage::new(self.bounds);
        let active = panel.visible == 1 && panel.action_visible != 0;
        for (row, ((bounds, align), (label, value))) in page
            .labels
            .into_iter()
            .zip([
                (54, Some(owner_name)),
                (55, Some(self.money(panel.minimum)?)),
                (if inspection.owned { 57 } else { 56 }, None),
            ])
            .enumerate()
        {
            // 401300 renders the price heading (label 4) only with the offer
            // controls active; while the auction notice stands in for them the
            // owner and guide-price rows stay and the heading goes.
            if row == 2 && !active {
                continue;
            }
            report_text::paint_title(
                fonts,
                &self.tab,
                bounds,
                &self.strings[label],
                align,
                self.text_palette[0],
            )?;
            if let Some(value) = value {
                report_text::paint_title(
                    fonts,
                    &self.tab,
                    bounds,
                    &value,
                    report_text::Align::Right,
                    self.text_palette[0],
                )?;
            }
        }
        if active {
            let mut backing = Surface::solid();
            backing.rect(page.backing, [0xcc183088; 4]);
            surfaces.push(backing);
            report_text::paint_title(
                fonts,
                &self.tab,
                page.amount,
                &self.money(panel.amount)?,
                report_text::Align::Centre,
                self.text_palette[0],
            )?;
            if panel.amount_visible != 0 {
                for i in 0..2 {
                    self.control_surface(
                        surfaces,
                        &self.offer_arrows[i],
                        state,
                        100 + i as u32,
                        self.amount_arrow_bounds[i],
                        false,
                    );
                }
            }
            self.control_surface(
                surfaces,
                &self.offer_buttons[ui::resolution_bank(self.display).0],
                state,
                35,
                self.offer_button_bounds,
                false,
            );
            // 405e8e..405ec0: the button's caption is font2, style4, in the
            // default colour.
            let mut caption = self.offer_button_fonts.clone();
            report_text::paint_title(
                &mut caption,
                &self.offer_button_tab,
                self.offer_button_bounds,
                &self.strings[if inspection.owned { 48 } else { 47 }],
                report_text::Align::Middle,
                self.text_palette[0],
            )?;
            surfaces.extend(caption);
        }
        Ok(())
    }
    fn rights_rows(
        &self,
        surfaces: &mut Vec<Surface>,
        fonts: &mut [Surface],
        state: &crate::utility_report::View,
    ) -> Result<(), String> {
        let Some(inspection) = state.property_rights_state() else {
            return Ok(());
        };
        if let Some(message) = inspection.message {
            report_text::paint_title(
                fonts,
                &self.tab,
                report_text::rights_message_bounds(self.bounds),
                &self.strings[message as usize],
                report_text::Align::Left,
                self.text_palette[0],
            )?;
        }
        if inspection.activate_visible {
            self.control_surface(
                surfaces,
                &self.offer_buttons[ui::resolution_bank(self.display).0],
                state,
                102,
                self.rights_button_bounds,
                false,
            );
            let mut caption = self.rights_fonts.clone();
            paint_rights_caption(
                &mut caption,
                &self.rights_tab,
                &self.strings[53],
                self.rights_button_bounds,
                // 40614e..406181: font0, style4, default colour.
                self.text_palette[0],
            )?;
            surfaces.extend(caption);
        }
        Ok(())
    }
    fn business_rows(
        &self,
        surfaces: &mut Vec<Surface>,
        fonts: &mut [Surface],
        report: &crate::block_information::Report,
        category: usize,
        state: &crate::utility_report::View,
    ) -> Result<(), String> {
        use crate::block_information::business::{Row, Value};
        let Some(businesses) = &report.businesses else {
            return Ok(());
        };
        let previous = if state.property_tab == 2 {
            state.previous_profit
        } else {
            state.previous_efficiency
        };
        let rows = businesses.rows(category, state.property_tab, previous);
        let period = matches!(state.property_tab, 2 | 3) && !matches!(rows, [Row::Empty]);
        if period {
            // 401130 paints the selector backing inside the arrow endpoints.
            let [left, top, _, bottom] = self.period_bounds[0];
            let mut band = Surface::solid();
            band.rect(
                [
                    left + 2.,
                    top + 2.,
                    self.period_bounds[1][0] + 5.,
                    bottom - 2.,
                ],
                [report_text::PEOPLE_BACKING_COLOR; 4],
            );
            surfaces.push(band);
            for i in 0..2 {
                self.control_surface(
                    surfaces,
                    &self.period_arrows[ui::resolution_bank(self.display).0][i],
                    state,
                    33 + i as u32,
                    self.period_bounds[i],
                    false,
                );
            }
            let top = self.bounds[1] + 45.;
            let value = &self.strings[if previous { 34 } else { 33 }];
            let width = ui::text_width(&self.tab, value, 1.)? as f32;
            ui::text_fit(
                fonts,
                &self.tab,
                value,
                [
                    (self.bounds[0] + self.bounds[2] - width) * 0.5,
                    top,
                    self.period_bounds[1][0],
                    top + 16.,
                ],
                false,
                self.text_palette[0],
            )?;
        }
        let layout = report_text::Layout {
            bounds: [
                self.bounds[0],
                self.bounds[1] + if period { 60. } else { 40. },
                if matches!(rows, [Row::Empty]) {
                    // 41f5ef: reserve the retained indicator's width even
                    // when the empty list hides its scrollbar.
                    self.bounds[2] - (self.scrollbar[2] - self.scrollbar[0])
                } else {
                    self.bounds[2] - 2.
                },
                self.bounds[3],
            ],
        };
        if matches!(rows, [Row::Empty]) {
            // 403327/403636/403aa1 append 1137 to the +8c rich-text
            // list built at 4061db -> 41f64c (font3, style0, Y inset3).
            // It has the whole body to wrap in, rather than one linked row.
            report_text::paint_message(
                fonts,
                &self.tab,
                &layout,
                &self.strings[1137],
                self.text_palette[0],
            )?;
            return Ok(());
        }
        let report_layout = self
            .property_report_layout(state, report, category)
            .unwrap();
        self.property_report_scrollbar(surfaces, state, report_layout);
        let layout = report_text::Layout {
            bounds: report_layout.list,
        };
        let count = layout.visible_rows();
        for (index, row) in rows.iter().skip(state.scroll).take(count).enumerate() {
            let mut heading = false;
            let mut rule = false;
            let colors = business_row_palette(row, state.report_tick())
                .map(|index| self.text_palette[index]);
            let (label, value) = match row {
                Row::Blank => continue,
                Row::Empty => (self.strings[1137].clone(), Vec::new()),
                Row::Heading(owner) => {
                    heading = true;
                    (
                        if *owner == 0 {
                            self.strings[1116].clone()
                        } else {
                            report.names[usize::from(*owner) - 1].clone()
                        },
                        Vec::new(),
                    )
                }
                Row::Total { amount, .. } => {
                    rule = true;
                    (self.strings[66].clone(), self.money(*amount)?)
                }
                Row::Business { label, value, .. } => {
                    let value = match value {
                        Value::Integer(v) => {
                            ui::integer_money(*v, &self.board_currency, self.currency_suffix)
                        }
                        Value::Money(v) => self.money(*v)?,
                        Value::Ratio(a, b) => format!("{a}/{b}").bytes().map(|v| v - 32).collect(),
                        Value::Label(id) => self.strings[*id as usize].clone(),
                    };
                    (self.strings[*label as usize].clone(), value)
                }
            };
            let mut decoration = Surface::solid();
            if heading {
                decoration.rect(layout.heading(index), [self.text_palette[17]; 4]);
            }
            if rule {
                layout.paint_subtotal_rule(&mut decoration, index);
            }
            surfaces.push(decoration);
            report_text::paint_linked_pair(
                fonts,
                &self.tab,
                &layout,
                index,
                [&label, &value],
                colors,
            )?;
        }
        Ok(())
    }
    fn property_background(&self, color: u32) -> Vec<Surface> {
        let mut surfaces = self.property_base.clone();
        let faded = (color & 0x00ff_ffff) | (((color >> 24) / 3) << 24);
        let mut title = Surface::solid();
        title.rect(self.property_title_bounds, [color, color, faded, faded]);
        surfaces.push(title);
        surfaces.push(self.property_title_icon.clone());
        surfaces
    }
    fn income_panel(
        &self,
        renderer: &Renderer,
        report: &crate::block_information::Report,
        utility: usize,
        state: &crate::utility_report::View,
        railroad: bool,
    ) -> Result<(PreparedScene, [f32; 4]), String> {
        let categories = if railroad {
            report.railroad_categories
        } else {
            report.utility_categories
        };
        let category = categories[utility];
        let mut surfaces = self.property_background(report.title_colors[category]);
        let mut fonts = self.fonts.clone();
        let mut title_font = self.property_title_fonts.clone();
        let mut body = self.ownership_fonts.clone();
        self.property_side_buttons(&mut surfaces, state, report, category);
        if !state.property_offer_open() && !state.property_rights_open() {
            self.property_buttons(&mut surfaces, &self.utility_tabs, state);
        }
        ui::text_widget_style4(
            &mut title_font,
            &self.property_title_tab,
            &self.title_labels[category],
            self.property_title_text_bounds,
            self.text_palette[0],
        )?;
        if state.property_offer_open() {
            self.offer_rows(
                &mut surfaces,
                &mut fonts,
                &mut body,
                report,
                category,
                state,
            )?;
        } else {
            let layout = crate::utility_report::Layout::new(self.bounds);
            let mut heading_background = Surface::solid();
            heading_background.rect(self.city_layout.header, [self.text_palette[17]; 4]);
            self.bar_title(
                &mut fonts,
                &self.strings[state.title((!railroad).then_some(utility))],
            )?;
            let owner_name = |owner: u8| -> Result<Vec<u8>, String> {
                if owner == 0 {
                    Ok(self.strings[1116].clone())
                } else {
                    report
                        .names
                        .get(owner as usize - 1)
                        .cloned()
                        .ok_or("utility landlord missing".into())
                }
            };
            let mut rows = vec![
                (
                    self.strings[27].clone(),
                    owner_name(report.owners[category])?,
                    0usize,
                ),
                (
                    self.strings[1393].clone(),
                    report.leases[category]
                        .to_string()
                        .bytes()
                        .map(|b| b - 32)
                        .collect(),
                    1usize,
                ),
            ];
            let replace = |source: &[u8], token: &[u8], value: &[u8]| {
                let mut out = source.to_vec();
                if let Some(i) = out.windows(token.len()).position(|w| w == token) {
                    out.splice(i..i + token.len(), value.iter().copied());
                }
                out
            };
            let encoded = |s: &str| s.bytes().map(|b| b - 32).collect::<Vec<_>>();
            let money = |amount: f32| self.money(amount);
            let mut headers = Vec::new();
            let mut separators = Vec::new();
            if state.details && railroad {
                rows.clear();
                let amounts = report
                    .railroads
                    .as_ref()
                    .ok_or("railroad income missing")?
                    .amounts(utility, true)?;
                let description = replace(
                    &self.strings[1814],
                    &encoded("%i"),
                    &self.short_labels[category],
                );
                let [l, _, r, _] = layout.line(0, false);
                let (offsets, copy) = openmt2001::prompt_queue::wrap_with_gap(
                    &self.tab,
                    &description,
                    (r - l) as i32,
                    -1,
                )?;
                for (line, pair) in offsets.windows(2).enumerate() {
                    let end = (pair[1] - 1).min(copy.len());
                    rows.push((copy[pair[0].min(end)..end].to_vec(), Vec::new(), line));
                }
                let start = offsets.len();
                for (i, id) in [1398, 1397, 1476].into_iter().enumerate() {
                    rows.push((self.strings[id].clone(), money(amounts[i])?, start + i));
                }
                separators.push(start + 2);
            } else if state.details {
                rows.clear();
                let owner = usize::from(report.owners[category]);
                let amounts = report.utilities.amounts(utility, true, owner)?;
                let mut row = 0;
                for player in (1..=report.names.len()).filter(|&player| player != owner) {
                    rows.push((owner_name(player as u8)?, money(amounts[row])?, row));
                    row += 1;
                }
                if owner != 0 {
                    rows.push((owner_name(0)?, money(amounts[row])?, row));
                    row += 1;
                }
                //403f91..4040c8 retains source roster order, excludes landlord,
                //then shows the total paid by others and the landlord's own saving.
                separators.push(row);
                rows.push((self.strings[1476].clone(), money(amounts[row])?, row));
                headers.push((row + 2, 1816));
                rows.push((owner_name(owner as u8)?, money(amounts[row + 1])?, row + 3));
            } else {
                //403b76..403ea4: landlord, lease, blank, revenue heading,
                //wrapped explanation, blank, four projections, blank, owners heading.
                headers.push((3usize, if railroad { 1810 } else { 1803 }));
                let projection_row = if railroad {
                    4
                } else {
                    let description = replace(
                        &self.strings[1804],
                        &encoded("%i"),
                        &self.short_labels[category],
                    );
                    let [left, _, right, _] = layout.line(4, false);
                    let (offsets, copy) = openmt2001::prompt_queue::wrap_with_gap(
                        &self.tab,
                        &description,
                        (right - left) as i32,
                        -1,
                    )?;
                    for (line, pair) in offsets.windows(2).enumerate() {
                        let end = (pair[1] - 1).min(copy.len());
                        rows.push((copy[pair[0].min(end)..end].to_vec(), Vec::new(), 4 + line));
                    }
                    4 + offsets.len() - 1 + 1
                };
                let projections = if railroad {
                    report
                        .railroads
                        .as_ref()
                        .ok_or("railroad income missing")?
                        .amounts(utility, false)?
                } else {
                    report.utilities.projections[utility].to_vec()
                };
                for (i, &amount) in projections.iter().enumerate() {
                    let label = if i == 0 {
                        replace(
                            &self.strings[1817],
                            &encoded("%i"),
                            &self.short_labels[category],
                        )
                    } else if i == 1 {
                        self.strings[1818].clone()
                    } else {
                        replace(
                            &self.strings[1819],
                            &encoded("%d"),
                            &encoded(&i.to_string()),
                        )
                    };
                    let value = money(amount)?;
                    rows.push((label, value, projection_row + i));
                }
                let owner_heading = projection_row + 5;
                headers.push((owner_heading, if railroad { 1820 } else { 1805 }));
                for (i, &id) in categories.iter().rev().enumerate() {
                    rows.push((
                        self.short_labels[id].clone(),
                        owner_name(report.owners[id])?,
                        owner_heading + 1 + i,
                    ));
                }
            }
            let header_rows = headers.iter().map(|&(row, _)| row).collect::<Vec<_>>();
            for (row, id) in headers {
                rows.push((self.strings[id].clone(), Vec::new(), row));
            }
            rows.sort_by_key(|&(_, _, row)| row);
            // 405669..4056d8 gives this list the same font3/gap2 columns as
            // the ordinary block list. 431a10 uses palette9 and moves an
            // overlapping value onto the following full-size line.
            let text_layout = report_text::Layout {
                bounds: layout.bounds,
            };
            let mut extra_lines = 0;
            for (label, value, row) in rows {
                let mut palette = self.text_palette;
                if separators.contains(&row) {
                    let [l, y, r, _] = layout.line(row + extra_lines, false);
                    heading_background.line([l, y + 2.], [r, y + 2.], 0xffe55f49);
                }
                if header_rows.contains(&row) {
                    heading_background.rect(layout.heading(row + extra_lines), [palette[17]; 4]);
                    palette[0] = palette[16];
                }
                extra_lines += report_text::paint_information_pair(
                    &mut fonts,
                    &self.tab,
                    &text_layout,
                    row + extra_lines,
                    [&label, &value],
                    &palette,
                )? - 1;
            }
            surfaces.push(heading_background);
        }
        surfaces.extend(fonts);
        surfaces.extend(title_font);
        surfaces.extend(body);
        self.selection_status(&mut surfaces, state)?;
        let draws = surfaces.iter().map(Surface::draw).collect::<Vec<_>>();
        Ok((
            renderer.prepare(
                &draws,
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
            )?,
            [0., 0., 196., 320.],
        ))
    }
    pub fn state(&self, scene: &Scene) -> Result<Option<Locator>, String> {
        self.state_from_records(
            scene.saved_business_catalog.as_ref(),
            &scene.saved_players,
            scene.saved_commodity_rows.as_ref(),
        )
    }
    pub fn state_from_records(
        &self,
        catalog: Option<&openmt2001::business_pool::BusinessCatalog>,
        saved_players: &[[u8; 0x1b8]],
        commodities: Option<&[[u8; 0x1c]; 32]>,
    ) -> Result<Option<Locator>, String> {
        catalog
            .map(|catalog| {
                for row in catalog.rows() {
                    let mask = u32::from_le_bytes(row[0x70..0x74].try_into().unwrap());
                    if u32::from(row[0x4c]) != mask.count_ones() {
                        return Err("Locator saved offer count/mask disagree".into());
                    }
                }
                let mut state = self.people_state()?;
                state.saved_panels = true;
                state.attach_players(crate::player_info::State::new(saved_players)?);
                state.other_rows = commodity_rows(
                    commodities.ok_or("missing Locator saved commodities")?,
                    &self.commodity_order,
                    self.memberships,
                )?;
                state.rows = rows(catalog, &self.order)?;
                state.catalog = Some(catalog.clone());
                Ok(state)
            })
            .transpose()
    }
    /// Fresh scripts mutate these same original BusinessInfo and Commodity
    /// rows. Keep their live values instead of requiring a saved catalog.
    pub fn runtime_state(&self, inputs: &RuntimeInputs) -> Result<Locator, String> {
        let mut state = self.people_state()?;
        state.saved_panels = true;
        state.rows = rows(&inputs.catalog, &self.order)?;
        state.other_rows = commodity_rows(
            &inputs.commodities,
            &self.commodity_order,
            inputs.memberships,
        )?;
        state.catalog = Some(inputs.catalog.clone());
        state.owned_eligible = inputs.owned_eligible;
        Ok(state)
    }
    pub fn people_state(&self) -> Result<Locator, String> {
        let mut player = crate::player_info::State::new(&[])?;
        player.set_visible_rows(self.finance_layout().list.visible_rows());
        Ok(Locator {
            strategic_state: None,
            activity: Default::default(),
            city_info: false,
            city_people: None,
            people_mode: 0,
            people_white: false,
            polls: None,
            poll_category: None,
            world_hover_category: None,
            bracket_visible: true,
            poll_info: false,
            ownership: None,
            rights: None,
            rights_mode: false,
            ownership_mode: false,
            prestige: None,
            prestige_mode: false,
            ownership_scroll: 0,
            prestige_scroll: 0,
            city_selection: [None; 2],
            animation_tick: 0,
            hover_tick: 0,
            city_visible_rows: self.city_report_layout().list.visible_rows(),
            pending_category: None,
            player_info: false,
            player,
            saved_panels: false,
            catalog: None,
            owned_rows: Vec::new(),
            my_business: true,
            owned_scroll: 0,
            owned_eligible: self.owned_eligible,
            other_rows: Vec::new(),
            commodity: false,
            other_selected: None,
            other_scroll: 0,
            rows: Vec::new(),
            open: false,
            selected: None,
            scroll: 0,
            pressed: None,
            list_input: ListInput::default(),
            hover: None,
            tutorial_activated: None,
            flash_tick: 0,
            dirty: true,
            prepared: None,
        })
    }
    pub fn prepare(
        &self,
        renderer: &Renderer,
        state: &Locator,
        scene: &Scene,
    ) -> Result<PreparedScene, String> {
        {
            let mut activity = state
                .activity
                .shared
                .lock()
                .map_err(|_| "C activity poisoned")?;
            self.prepare_graph(
                renderer,
                state,
                scene,
                true,
                true,
                None,
                state.navigation_report_mode(),
                &mut activity.world.messages,
            )
        }
    }
    ///C body and D world/report producers have separate actual owners.
    ///Tint keys are original600-building slot identities, not render indices.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_graph(
        &self,
        renderer: &Renderer,
        state: &Locator,
        scene: &Scene,
        c_body: bool,
        d_body: bool,
        colors: Option<&[u32; 600]>,
        report_mode: u32,
        message_counter: &mut u32,
    ) -> Result<PreparedScene, String> {
        let canvas = world_overlay_canvas(renderer, scene.world_size);
        let mut surfaces = Vec::new();
        let colors = colors.or_else(|| state.activity_colors());
        let layers = state.map_layers();
        // 0x42a752 submits residents on every City View page. Other pages
        // retain the marker mode selected by City Information (global5336bc).
        if d_body && layers.citizen_dots {
            let white_people = state.white_people(report_mode);
            let mut dots = self.people_dot.clone();
            if let Some(report) = &state.city_people {
                let matrix = glam::Mat4::from_cols_array(&scene.camera);
                for marker in report.markers.iter().filter(|m| m.visible) {
                    let [x, y, z] = marker.position;
                    let clip = matrix * glam::Vec4::new(x, y, z, 1.);
                    if clip.w <= 0. || clip.z < 0. || clip.z > clip.w {
                        continue;
                    }
                    let point = world_overlay_point(clip, canvas);
                    dots.quad(
                        crate::people_markers::quad(point),
                        [[0., 1.], [0., 0.], [1., 0.], [1., 1.]],
                        [if white_people {
                            0xffff_ffff
                        } else {
                            marker.colors[state.people_mode]
                        }; 4],
                    );
                }
            }
            surfaces.insert(0, dots);
        }
        if d_body && state.body_open() && state.city_info && report_mode == 2 {
            let mut stars = self.prestige_star.clone();
            if let Some(report) = &state.prestige {
                for &id in &report.overlay_categories {
                    let [x, z] = self.category_centers[id];
                    let matrix = glam::Mat4::from_cols_array(&scene.camera);
                    let clip = matrix * glam::Vec4::new(x, 0., z, 1.);
                    if clip.w <= 0. || clip.z < 0. || clip.z > clip.w {
                        continue;
                    }
                    let point = world_overlay_point(clip, canvas);
                    for [l, t] in crate::prestige_stars::positions(
                        report.values[id],
                        point,
                        self.star_size,
                        self.star_bias,
                    )? {
                        let r = l + self.star_size[0] as f32;
                        let b = t + self.star_size[1] as f32;
                        stars.quad(
                            [[l, t], [l, b], [r, b], [r, t]],
                            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                            [0xffffffff; 4],
                        );
                    }
                }
            }
            surfaces.insert(0, stars);
        }
        if d_body && state.body_open() && state.city_info && report_mode == 3 {
            let mut badges = Vec::new();
            if let (Some(report), Some(prestige)) = (&state.ownership, &state.prestige) {
                for &id in &prestige.overlay_categories {
                    let [x, z] = self.category_centers[id];
                    let clip =
                        glam::Mat4::from_cols_array(&scene.camera) * glam::Vec4::new(x, 0., z, 1.);
                    if clip.w <= 0. || clip.z < 0. || clip.z > clip.w {
                        continue;
                    }
                    let point = world_overlay_point(clip, canvas);
                    let badge = report.badges[id];
                    let mut background = Surface::solid();
                    for (radius, color) in [
                        (19., self.ownership_styles[badge.character.unwrap_or(10)].0),
                        (15., 0x55000000),
                    ] {
                        let [l, t, r, b] = crate::ownership_badges::rect(point, radius);
                        background.quad(
                            [[l, t], [l, b], [r, b], [r, t]],
                            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                            [color; 4],
                        );
                    }
                    badges.push(background);
                    if let Some(c) = badge.character {
                        let mut icon = self.ownership_icons[c].clone();
                        let [l, t, r, b] =
                            crate::ownership_badges::icon_rect(point, [icon.width, icon.height]);
                        icon.quad(
                            [[l, t], [l, b], [r, b], [r, t]],
                            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                            [0xffffffff; 4],
                        );
                        badges.push(icon);
                        let point = crate::ownership_badges::count_point(
                            point,
                            self.ownership_label_widths[id],
                            badge.remaining,
                        );
                        let encoded: Vec<_> = badge
                            .remaining
                            .to_string()
                            .bytes()
                            .map(|c| c - 32)
                            .collect();
                        let mut fonts = self.ownership_fonts.clone();
                        for q in openmt2001::font::Font::parse(&self.ownership_tab)?.layout(
                            &encoded,
                            openmt2001::font::Layout {
                                origin: point,
                                depth: 0.5,
                                scale: 1.,
                                gap: 0,
                                baseline: -1,
                            },
                        )? {
                            fonts[q.page].quad(
                                q.positions.map(|p| [p[0], p[1]]),
                                q.uv,
                                [0xffffffff; 4],
                            );
                        }
                        badges.extend(fonts);
                    }
                }
            }
            badges.append(&mut surfaces);
            surfaces = badges;
        }
        if d_body && state.body_open() && state.city_info && report_mode == 4 {
            let mut badges = Vec::new();
            if let (Some(rights), Some(prestige)) = (&state.rights, &state.prestige) {
                for &id in &prestige.overlay_categories {
                    let [x, z] = self.category_centers[id];
                    let clip =
                        glam::Mat4::from_cols_array(&scene.camera) * glam::Vec4::new(x, 0., z, 1.);
                    if clip.w <= 0. || clip.z < 0. || clip.z > clip.w {
                        continue;
                    }
                    let point = world_overlay_point(clip, canvas);
                    let c = rights.categories[id];
                    // 0x42b773 skips mode 2 in the map producer, although
                    // the shared 0x42b3a0 marker painter supports that mode.
                    if c.mode == 2 {
                        continue;
                    }
                    if let Some(badge) = crate::city_rights::badge(
                        c.mode,
                        c.owner == rights.owner_number,
                        point,
                        [self.rights_icon.width, self.rights_icon.height],
                        state.animation_tick,
                    ) {
                        self.draw_rights_badge(&mut badges, badge);
                        if c.owner != 0 {
                            let mut fonts = self.ownership_fonts.clone();
                            let encoded = c
                                .remaining
                                .to_string()
                                .bytes()
                                .map(|b| b - 32)
                                .collect::<Vec<_>>();
                            for q in openmt2001::font::Font::parse(&self.ownership_tab)?.layout(
                                &encoded,
                                openmt2001::font::Layout {
                                    origin: crate::city_rights::text_point(point, c.remaining),
                                    depth: 0.5,
                                    scale: 1.,
                                    gap: 0,
                                    baseline: -1,
                                },
                            )? {
                                fonts[q.page].quad(
                                    q.positions.map(|p| [p[0], p[1]]),
                                    q.uv,
                                    [0xffffffff; 4],
                                );
                            }
                            badges.extend(fonts);
                        }
                    }
                }
            }
            badges.append(&mut surfaces);
            surfaces = badges;
        }
        // 0x42a71a checks the map's show-rows flag, not the active page;
        // 0x42a6da enables it for the shared City View map.
        if d_body && layers.labels_and_icons {
            let mut labels = Vec::new();
            if let Some(report) = &state.prestige {
                for &id in &report.overlay_categories {
                    let [x, z] = self.category_centers[id];
                    let clip =
                        glam::Mat4::from_cols_array(&scene.camera) * glam::Vec4::new(x, 0., z, 1.);
                    if clip.w <= 0. || clip.z < 0. || clip.z > clip.w {
                        continue;
                    }
                    let point = world_overlay_point(clip, canvas);
                    let mut fonts = self.ownership_fonts.clone();
                    for q in crate::strategic_labels::label_glyphs(
                        &self.ownership_tab,
                        &self.short_labels[id],
                        point,
                        self.ownership_label_widths[id],
                    )? {
                        fonts[q.page].quad(
                            q.positions.map(|p| [p[0], p[1]]),
                            q.uv,
                            [0xffffffff; 4],
                        );
                    }
                    labels.extend(fonts);
                    if let Some((source, color)) = &self.civic_icons[id] {
                        let mut bg = Surface::solid();
                        let [l, t, r, b] = crate::strategic_labels::background(point);
                        bg.quad(
                            [[l, t], [l, b], [r, b], [r, t]],
                            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                            [*color; 4],
                        );
                        labels.push(bg);
                        let mut icon = source.clone();
                        let [l, t] =
                            crate::strategic_labels::icon_point(point, [icon.width, icon.height]);
                        let r = l + icon.width as f32;
                        let b = t + icon.height as f32;
                        icon.quad(
                            [[l, t], [l, b], [r, b], [r, t]],
                            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                            [0xffffffff; 4],
                        );
                        labels.push(icon);
                    }
                }
            }
            labels.append(&mut surfaces);
            surfaces = labels;
        }
        if let Some(id) = state.bracket_category().filter(|_| d_body)
            && state
                .prestige
                .as_ref()
                .is_some_and(|p| p.overlay_categories.contains(&id))
        {
            let [x, z] = self.category_centers[id];
            let clip = glam::Mat4::from_cols_array(&scene.camera) * glam::Vec4::new(x, 0., z, 1.);
            if clip.w > 0. && clip.z >= 0. && clip.z <= clip.w {
                let point = world_overlay_point(clip, canvas);
                //Actual42bff0 counter is owned by D, advanced at UI dispatch.
                let bracket = crate::strategic_selection::brackets(point, *message_counter as i32);
                *message_counter = bracket.counter as u32;
                let mut draw = Surface::solid();
                for rect in bracket.rectangles {
                    draw.rect(rect, [bracket.color; 4]);
                }
                // Draw above map badges while retaining panel occlusion.
                let before_panel = surfaces
                    .len()
                    .saturating_sub(if d_body && state.body_open() {
                        self.base.len()
                    } else {
                        0
                    });
                surfaces.insert(before_panel, draw);
            }
        }
        // 0x40fa00 tab 3 / 0x4120f0 draw the polled block's pulsing image
        // from the City window draw, after the map panel and its brackets.
        if d_body
            && let Some(id) = state.poll_marker_category()
            && let Some(marker) = self.poll_marker(id, &scene.camera, canvas, state.flash_tick)
        {
            let before_panel = surfaces.len().saturating_sub(if state.body_open() {
                self.base.len()
            } else {
                0
            });
            surfaces.insert(before_panel, marker);
        }
        let mut world_surfaces = std::mem::take(&mut surfaces);
        if c_body {
            surfaces = if state.body_open() {
                self.base.clone()
            } else {
                Vec::new()
            };
            if state.body_open()
                && state.city_info
                && !state.prestige_mode
                && !state.ownership_mode
                && !state.rights_mode
            {
                // 40faa0 paints the selector backing before the arrow widgets.
                let page = report_text::PeoplePage::new(self.bounds, self.people_selector);
                let mut backing = Surface::solid();
                backing.rect(page.backing, [report_text::PEOPLE_BACKING_COLOR; 4]);
                surfaces.push(backing);
                for right in [false, true] {
                    let action = Action::PeopleStep(right);
                    let mut arrow =
                        self.people_arrows[usize::from(right)][if state.hover == Some(action) {
                            if state.pressed == Some(action) { 1 } else { 2 }
                        } else {
                            0
                        }]
                        .clone();
                    let [l, t, r, b] = self.people_arrow_bounds(right);
                    arrow.quad(
                        [[l, t], [l, b], [r, b], [r, t]],
                        [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                        [0xffffffff; 4],
                    );
                    surfaces.push(arrow);
                }
            }
            for (action, bounds) in [
                (Action::City, [5.6, 53.6, 28.8, 76.8]),
                (Action::Player, [5.6, 77.6, 28.8, 100.8]),
                (Action::Toggle, [5.6, 101.6, 28.8, 124.8]),
                (Action::Poll, [5.6, 125.6, 28.8, 148.8]),
            ] {
                if (action == Action::Player && state.player.players.is_empty())
                    || (action == Action::Toggle && !state.saved_panels)
                {
                    continue;
                }
                if action == Action::Poll && state.polls.is_none() {
                    continue;
                }
                if action == Action::City && state.city_people.is_none() {
                    continue;
                }
                let mut background = state
                    .city_icon_background(&self.city_icon_backgrounds, action)
                    .clone();
                let [l, t, r, b] = bounds;
                background.quad(
                    [[l, t], [l, b], [r, b], [r, t]],
                    [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                    [0xffffffff; 4],
                );
                surfaces.push(background);
            }
            if state.polls.is_some() {
                surfaces.push(self.poll_icon.clone());
            }
            if state.saved_panels {
                surfaces.push(self.icon.clone());
            }
            if !state.player.players.is_empty() {
                surfaces.push(self.player_icon.clone());
            }
            if state.city_people.is_some() {
                surfaces.push(self.city_icon.clone());
            }
            let mut fonts = self.fonts.clone();
            let mut solid = Surface::solid();
            if state.body_open() && (state.city_info || state.player_info) {
                surfaces.extend(navigator_report::paint_title(
                    &self.property_title_fonts,
                    &self.property_title_tab,
                    &self.strings[if state.city_info { 1450 } else { 1452 }],
                    self.navigator_title_bounds,
                    self.text_palette[0],
                )?);
            }
            if state.body_open() && state.poll_info {
                surfaces.extend(self.navigator_title(&self.strings[11])?);
                self.poll_report(
                    state,
                    scene.saved_commodity_rows.as_ref(),
                    &mut fonts,
                    &mut solid,
                )?;
            } else if state.body_open() && state.city_info {
                solid.rect(self.city_header, [self.text_palette[17]; 4]);
                if state.rights_mode {
                    surfaces.extend(self.rights_report(&mut fonts, state.animation_tick)?);
                } else if state.prestige_mode || state.ownership_mode {
                    surfaces.extend(self.city_report(state, &mut fonts)?);
                } else {
                    self.people_report(state, &mut fonts, &mut solid)?;
                }
                if state.ownership.is_some() {
                    // 0x40fe50 page 0: four tabs, whichever buttons show.
                    let raised = if state.rights_mode {
                        2
                    } else if state.ownership_mode {
                        3
                    } else if state.prestige_mode {
                        1
                    } else {
                        0
                    };
                    surfaces.extend(self.city_tab_strip(4, Some(raised), false));
                    for i in 0..4 {
                        if i == 2 && state.rights.is_none() {
                            continue;
                        }
                        let action = Action::CityMode(i as u8);
                        let selected = i == raised;
                        let mut background = self.tab_backing(ui::TabState::of(
                            selected,
                            false,
                            state.pressed == Some(action),
                            state.hover == Some(action),
                        ));
                        let [l, t, r, b] = self.city_modes.buttons[i];
                        background.quad(
                            [[l, t], [l, b], [r, b], [r, t]],
                            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                            [0xffffffff; 4],
                        );
                        surfaces.push(background);
                        surfaces.push(self.city_tab_icon(i));
                    }
                }
            } else if state.body_open() && state.player_info {
                surfaces.extend(self.player_report(state, &mut fonts)?);
            } else if state.body_open() {
                surfaces.extend(self.navigator_title(&self.strings[1451])?);
                let mode = if state.my_business {
                    0
                } else if state.commodity {
                    2
                } else {
                    1
                };
                // 0x40fe50 page 2: three tabs.
                surfaces.extend(self.city_tab_strip(3, Some(mode), false));
                for index in 0..3 {
                    let action = Action::Mode(index);
                    let mut background = self.tab_backing(ui::TabState::of(
                        index == mode,
                        false,
                        state.pressed == Some(action),
                        state.hover == Some(action),
                    ));
                    let [l, t, r, b] = self.city_modes.buttons[index];
                    background.quad(
                        [[l, t], [l, b], [r, b], [r, t]],
                        [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                        [0xffffffff; 4],
                    );
                    surfaces.push(background);
                    let mut icon = self.locator_tabs[index].clone();
                    let [l, t, r, b] = self.city_modes.icons[index];
                    icon.quad(
                        [[l, t], [l, b], [r, b], [r, t]],
                        [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                        [0xffffffff; 4],
                    );
                    surfaces.push(icon);
                }
                solid.rect(self.city_header, [self.text_palette[17]; 4]);
                self.city_bar_title(&mut fonts, &self.strings[1447 + mode])?;
                surfaces.extend(self.locate_list(state)?);
            }
            surfaces.push(solid);
            surfaces.extend(fonts);
        } //C body and child owners
        // 0x42ad50 projects civic icons/labels from category world centres;
        // footprints and the other D markers share the map viewport. Only the
        // following C panel surfaces belong to the centred 4:3 HUD under aspect.
        let world_overlay_count = 1 + world_surfaces.len();
        world_surfaces.extend(surfaces);
        surfaces = world_surfaces;
        let footprint = if d_body {
            self.footprints_graph(state, scene, colors)?
        } else {
            Surface::solid()
        };
        let mut ground = footprint.draw();
        ground.view_projection = Some(scene.camera);
        let camera = [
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
        let mut world_camera = camera;
        world_camera[0] = 2. / canvas[0];
        world_camera[5] = -2. / canvas[1];
        let mut draws = vec![ground];
        draws.extend(surfaces.iter().enumerate().map(|(index, surface)| {
            let mut draw = surface.draw();
            if index < world_overlay_count - 1 {
                draw.view_projection = Some(world_camera);
            }
            draw
        }));
        let mut prepared = renderer.prepare(&draws, camera, None)?;
        prepared.set_world_overlay_prefix(world_overlay_count)?;
        Ok(prepared)
    }
    // 40d080 creates the common font1/style4 page title; 40fe50 selects
    // LOCATOR (1451) or COMMISSION POLL (11) in that same widget.
    fn navigator_title(&self, text: &[u8]) -> Result<Vec<Surface>, String> {
        navigator_report::paint_title(
            &self.property_title_fonts,
            &self.property_title_tab,
            text,
            self.navigator_title_bounds,
            self.text_palette[0],
        )
    }
    fn poll_layout(&self) -> report_text::PollPage {
        // 40d080 queries the same primary image used by the offer button.
        let (bank, divisor) = ui::resolution_bank(self.display);
        let divider_height = self.offer_buttons[bank][0].height * 480 / divisor[1];
        report_text::PollPage::new(self.bounds, divider_height)
    }

    fn locate_list(&self, state: &Locator) -> Result<Vec<Surface>, String> {
        let bounds = if state.my_business {
            self.owned_list()
        } else {
            self.list
        };
        let layout = navigator_report::Layout {
            list: report_text::Layout { bounds },
            scrollbar: self.scrollbar,
        };
        let (count, scroll) = if state.my_business {
            (state.owned_rows.len(), state.owned_scroll)
        } else {
            (state.rows.len(), state.scroll)
        };
        let mut pages = self.fonts.clone();
        let mut solid = Surface::solid();
        for i in 0..layout.list.visible_rows().min(count.saturating_sub(scroll)) {
            let (label, heading, selected) = if state.my_business {
                let row = &state.owned_rows[scroll + i];
                if row.label == u32::MAX {
                    continue;
                }
                if row.label == 1136 {
                    // 0x4138b0 appends the empty message to +0xb10's left
                    // text column. 0x40e830 gives it the full owned-list
                    // width; font3/style0 wraps it with a two-unit line gap.
                    report_text::paint_message(
                        &mut pages,
                        &self.tab,
                        &layout.list,
                        &self.strings[1136],
                        self.text_palette[0],
                    )?;
                    continue;
                }
                let heading = row.label & 0x8000_0000 != 0;
                let label = if heading {
                    &self.block_labels[(row.label & 0x7fff_ffff) as usize]
                } else {
                    self.strings
                        .get(row.label as usize)
                        .ok_or("owned-business Locator label outside language")?
                };
                (label.as_slice(), heading, false)
            } else {
                let row = &state.rows[scroll + i];
                if row.label == u32::MAX {
                    continue;
                }
                (
                    self.strings
                        .get(row.label as usize)
                        .ok_or("Locator label leaves language")?
                        .as_slice(),
                    row.kind == u32::MAX,
                    state.selected == Some(row.kind) && row.kind != u32::MAX,
                )
            };
            paint_locate_row(
                &mut pages,
                &self.tab,
                &mut solid,
                &layout.list,
                i,
                label,
                heading,
                selected,
                &self.text_palette,
            )?;
        }
        let mut out = self.navigator_list().paint_scrollbar(
            solid,
            &layout,
            count,
            scroll,
            state.hover,
            state.pressed,
        );
        out.extend(pages);
        Ok(out)
    }
    fn poll_report(
        &self,
        state: &Locator,
        commodities: Option<&[[u8; 0x1c]; 32]>,
        fonts: &mut [Surface],
        solid: &mut Surface,
    ) -> Result<(), String> {
        let page = self.poll_layout();
        let poll = state
            .poll_category
            .and_then(|i| state.polls.as_ref().and_then(|p| p.get(i)));
        let caption = if poll.is_some() {
            state
                .poll_category
                .and_then(|i| self.block_labels.get(i))
                .unwrap_or(&self.strings[1465])
        } else {
            &self.strings[1465]
        };
        // 411c90 puts both the empty prompt and selected name in +ab4.
        paint_poll_caption(
            fonts,
            &self.tab,
            caption,
            page.caption,
            self.text_palette[0],
        )?;
        let Some(poll) = poll else {
            return Ok(());
        };
        let count: Vec<_> = poll.residents.to_string().bytes().map(|b| b - 32).collect();
        report_text::paint_information_pair(
            fonts,
            &self.tab,
            &page.summary,
            0,
            [&self.strings[25], &count],
            &self.text_palette,
        )?;
        if poll.residents == 0 {
            report_text::paint_message(
                fonts,
                &self.tab,
                &page.body,
                &self.strings[1138],
                self.text_palette[0],
            )?;
        } else if let Some(commodities) = commodities {
            let ranked = poll.ranked();
            // 4122f0 only appends the heading when there is a nonzero result.
            if !ranked.is_empty() {
                let mut heading = page.body.line(0, false);
                heading[3] += report_text::ROW_PITCH;
                ui::text(
                    fonts,
                    &self.tab,
                    &self.strings[26],
                    heading,
                    false,
                    self.text_palette[16],
                )?;
                solid.rect(page.heading_band(), [self.text_palette[17]; 4]);
            }
            let mut row = 1;
            for (id, count) in ranked {
                if row >= page.body.visible_rows() {
                    break;
                }
                let label = u32::from_le_bytes(commodities[id][8..12].try_into().unwrap()) as usize;
                let label = self
                    .strings
                    .get(label)
                    .ok_or("poll commodity label outside language")?;
                let count: Vec<_> = count.to_string().bytes().map(|b| b - 32).collect();
                row += report_text::paint_information_pair(
                    fonts,
                    &self.tab,
                    &page.body,
                    row,
                    [label, &count],
                    &self.text_palette,
                )?;
            }
        }
        Ok(())
    }
    fn city_report(&self, state: &Locator, fonts: &mut [Surface]) -> Result<Vec<Surface>, String> {
        self.city_bar_title(
            fonts,
            &self.strings[if state.prestige_mode { 1443 } else { 1445 }],
        )?;
        navigator_report::City {
            list: self.navigator_list(),
            short_labels: &self.short_labels,
            ownership_labels: &self.ownership_report_labels,
        }
        .paint(state, &self.city_report_layout())
    }
    fn draw_rights_badge(&self, out: &mut Vec<Surface>, badge: crate::city_rights::Badge) {
        out.extend(navigator_report::paint_rights_badge(
            &self.rights_icon,
            badge,
        ));
    }
    fn rights_report(&self, fonts: &mut [Surface], tick: u32) -> Result<Vec<Surface>, String> {
        self.city_bar_title(fonts, &self.strings[1444])?;
        navigator_report::Rights {
            pages: &self.fonts,
            tab: &self.tab,
            descriptions: &self.ownership_fonts,
            description_tab: &self.ownership_tab,
            strings: &self.strings,
            icon: &self.rights_icon,
            color: self.text_palette[0],
        }
        .paint(self.bounds, tick)
    }
    fn people_report(
        &self,
        state: &Locator,
        fonts: &mut [Surface],
        solid: &mut Surface,
    ) -> Result<(), String> {
        // Original 410f89 names the page; 4105ef sets its People caption.
        self.city_bar_title(fonts, &self.strings[1442])?;
        let page = report_text::PeoplePage::new(self.bounds, self.people_selector);
        ui::text_widget_style4(
            fonts,
            &self.tab,
            &self.strings[1802],
            page.caption,
            self.text_palette[0],
        )?;
        report_text::paint_title(
            fonts,
            &self.tab,
            page.selector,
            &self.strings[crate::people_markers::LABELS[state.people_mode] as usize],
            report_text::Align::Centre,
            self.text_palette[0],
        )?;
        if let Some(report) = &state.city_people {
            for (i, row) in report.rows.iter().enumerate() {
                if row.style == 1 {
                    solid.rect(page.heading(i), [self.text_palette[17]; 4]);
                }
                if row.style != 0 || state.people_mode == 0 {
                    continue;
                }
                let start = 3 + (state.people_mode - 1) * 5;
                if (start..start + 3).contains(&i) {
                    let color = self.people_palette[i - start];
                    // 40faa0 uses fixed colour-key strips, independently of
                    // the list widget: 137/148/159, then +55 per section.
                    let [l, _, r, _] = page.list.bounds;
                    let y = 137.
                        + (state.people_mode - 1) as f32 * 55.
                        + (i - start) as f32 * report_text::ROW_PITCH;
                    solid.rect(
                        [l, y, r, y + 10.],
                        [color, color, color & 0xffffff, color & 0xffffff],
                    );
                }
            }
            report_text::paint_people_rows(
                fonts,
                &self.tab,
                &self.strings,
                &report.rows,
                &page,
                &self.text_palette,
            )?;
        }
        Ok(())
    }
    fn player_report(
        &self,
        state: &Locator,
        fonts: &mut [Surface],
    ) -> Result<Vec<Surface>, String> {
        let mut backing = Surface::solid();
        backing.rect(
            self.player_period_backing(),
            [crate::player_info::PERIOD_BACKING_COLOR; 4],
        );
        let mut surfaces = vec![backing];
        let ordered = state.player_display_order();
        // 0x40fe50 page 1: one tab per active player, the shown player's
        // raised.
        let raised = ordered
            .iter()
            .position(|p| state.player.players.get(state.player.selected) == Some(p));
        surfaces.extend(self.city_tab_strip(ordered.len(), raised, false));
        for (position, player) in ordered.iter().enumerate() {
            let character = u32::from_le_bytes(
                state.player.records[*player][0x14c..0x150]
                    .try_into()
                    .unwrap(),
            ) as usize;
            let selected = state.player.players.get(state.player.selected) == Some(player);
            let action = Action::PlayerSelect {
                player: *player,
                position,
            };
            //443139..443185: selected state overrides press/hover textures.
            let variant = if selected {
                3
            } else if state.pressed == Some(action) {
                2
            } else if state.hover == Some(action) {
                1
            } else {
                0
            };
            let mut button = self
                .player_buttons
                .get(character)
                .ok_or("player character button")?[variant]
                .clone();
            let rect = *self
                .city_modes
                .buttons
                .get(position)
                .ok_or("more than six active player buttons")?;
            let [l, t, r, b] = rect;
            button.quad(
                [[l, t], [l, b], [r, b], [r, t]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [0xffffffff; 4],
            );
            surfaces.push(button);
            let mut icon = self.ownership_icons[character].clone();
            let [l, t, r, b] = crate::player_info::portrait_inset(rect)?;
            icon.quad(
                [[l, t], [l, b], [r, b], [r, t]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [0xffffffff; 4],
            );
            surfaces.push(icon);
        }
        let name = finance_player_name(
            &state.player,
            &self.tab,
            self.strings.first().ok_or("finance language map missing")?,
        )?;
        let token = [b'%' - 32, b's' - 32];
        let format = &self.strings[1446];
        let at = format
            .windows(2)
            .position(|v| v == token)
            .ok_or("finance title substitution missing")?;
        let mut title = format[..at].to_vec();
        title.extend(name);
        title.extend_from_slice(&format[at + 2..]);
        self.city_bar_title(fonts, &title)?;
        for (i, rect) in self.player_period_rects().into_iter().enumerate() {
            let action = Action::PeriodStep(i != 0);
            let variant = if state.pressed == Some(action) {
                2
            } else if state.hover == Some(action) {
                1
            } else {
                0
            };
            let mut arrow = self.people_arrows[i][variant].clone();
            let [l, t, r, b] = rect;
            arrow.quad(
                [[l, t], [l, b], [r, b], [r, t]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [0xffffffff; 4],
            );
            surfaces.push(arrow);
        }
        let rects = self.player_period_rects();
        ui::text(
            fonts,
            &self.tab,
            &self.strings[if state.player.today { 33 } else { 34 }],
            [rects[0][2], rects[0][1], rects[1][0], rects[0][3]],
            true,
            self.text_palette[0],
        )?;
        let mut section = Surface::solid();
        section.rect(self.city_header, [self.text_palette[17]; 4]);
        surfaces.push(section);
        surfaces.extend(self.navigator_list().paint(
            &state.player,
            &self.finance_layout(),
            state.hover,
            state.pressed,
        )?);
        Ok(surfaces)
    }
    fn navigator_list(&self) -> navigator_report::List<'_> {
        navigator_report::List {
            pages: &self.fonts,
            tab: &self.tab,
            strings: &self.strings,
            palette: &self.text_palette,
            arrows: &self.scrollbar_textures,
        }
    }
    fn city_report_layout(&self) -> navigator_report::Layout {
        // 40d080 stores 432ff0(image105.width) at +b50; 40e690/40e9d0
        // reserve that integer width, which is 15 rather than 16 at 1024.
        let (bank, divisor) = ui::resolution_bank(self.display);
        let width = self.city_slider_widths[bank] * 640 / divisor[0];
        navigator_report::Layout::city(self.bounds, width as f32)
    }
    fn finance_layout(&self) -> navigator_report::Layout {
        navigator_report::Layout::new(self.bounds, self.scrollbar[2] - self.scrollbar[0])
    }
    // Original 410130 (from 40fe50 on the Player Info tab): the navy backing
    // behind the period caption, from texture97's extents and the main bounds.
    fn player_period_backing(&self) -> [f32; 4] {
        let texture = &self.people_arrows[0][0];
        crate::player_info::period_backing(self.bounds, [texture.width, texture.height])
    }
    // Original40dd0a..40df24: texture97 dimensions and main-window bounds.
    fn player_period_rects(&self) -> [[f32; 4]; 2] {
        let texture = &self.people_arrows[0][0];
        let [left, right, _] =
            crate::player_info::period_layout(self.bounds, [texture.width, texture.height]);
        [left, right]
    }
    /// 0x42b180: the poll-selection image centred on the polled block's
    /// projected point, tinted white with alpha from the command tick.
    fn poll_marker(
        &self,
        id: usize,
        camera: &[f32; 16],
        canvas: [f32; 2],
        tick: u32,
    ) -> Option<Surface> {
        let [x, z] = *self.category_centers.get(id)?;
        let clip = glam::Mat4::from_cols_array(camera) * glam::Vec4::new(x, 0., z, 1.);
        if clip.w <= 0. || clip.z < 0. || clip.z > clip.w {
            return None;
        }
        let point = world_overlay_point(clip, canvas);
        let half = [
            (self.poll_marker.width as i32 / 2) as f32,
            (self.poll_marker.height as i32 / 2) as f32,
        ];
        let tint = poll_marker_alpha(tick) << 24 | 0x00ff_ffff;
        let mut marker = self.poll_marker.clone();
        let [l, t] = [point[0] - half[0], point[1] - half[1]];
        let [r, b] = [point[0] + half[0], point[1] + half[1]];
        marker.quad(
            [[l, t], [l, b], [r, b], [r, t]],
            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            [tint; 4],
        );
        Some(marker)
    }
    #[cfg(test)]
    fn footprints(&self, state: &Locator, scene: &Scene) -> Result<Surface, String> {
        self.footprints_graph(state, scene, None)
    }
    fn footprints_graph(
        &self,
        state: &Locator,
        scene: &Scene,
        colors: Option<&[u32; 600]>,
    ) -> Result<Surface, String> {
        let mut surface = Surface::solid();
        let layers = state.map_layers();
        if !layers.footprints {
            return Ok(surface);
        }
        if !layers.locate_highlight && !layers.poll_highlight {
            return city_information_footprints(
                &self.owner_palette,
                &scene.inspection_buildings,
                colors,
            );
        }
        let catalog = state
            .strategic_state
            .as_ref()
            .map(|s| &s.input.catalog)
            .or(state.catalog.as_ref())
            .or(scene.saved_business_catalog.as_ref());
        // The Poll page flashes the one group its page setup stores as the
        // key; no commodity or owned-business key is live there.
        let (selected, commodity, owned) = if layers.locate_highlight {
            (
                state.world_selected()?,
                state.commodity,
                state
                    .strategic_state
                    .as_ref()
                    .and_then(|s| (s.owned_index != u32::MAX).then_some(s.owned_index))
                    .or_else(|| match state.hover {
                        Some(Action::OwnedBusiness(index)) => scene
                            .inspection_buildings
                            .get(index)
                            .and_then(|b| b.runtime_slot.or(b.saved_slot))
                            .and_then(|slot| state.activity_owned_reference(slot)),
                        _ => None,
                    }),
            )
        } else {
            (
                Some(openmt2001::gameplay_values::panels::POLL_HIGHLIGHT_GROUP),
                false,
                None,
            )
        };
        for building in &scene.inspection_buildings {
            let base = if let Some(colors) = colors {
                let slot = building
                    .runtime_slot
                    .or(building.saved_slot)
                    .ok_or("D footprint has no actual600-slot identity")?;
                *colors
                    .get(slot)
                    .ok_or("D footprint slot leaves600-record arena")?
            } else {
                owner_color(&self.owner_palette, building.saved_owner_character)?
            };
            let color = locate_footprint_color(
                building,
                catalog,
                base,
                commodity,
                selected,
                owned,
                state.flash_tick,
            );
            append_footprint(&mut surface, building, color);
        }
        Ok(surface)
    }
    pub fn refresh_extents(&self) -> [usize; 2] {
        [self.visible(), self.owned_visible()]
    }
    fn visible(&self) -> usize {
        report_text::Layout { bounds: self.list }.visible_rows()
    }
    // Original40e830: body top+40, body bottom-5, width reduced by
    // generic texture105; both linked text columns use native font3.
    fn owned_list(&self) -> [f32; 4] {
        [
            self.list[0],
            self.bounds[1] + 40.,
            self.list[2] + 4.,
            self.bounds[3] - 5.,
        ]
    }
    fn owned_visible(&self) -> usize {
        let bounds = self.owned_list();
        report_text::Layout { bounds }.visible_rows()
    }
    fn active_list(&self, state: &Locator) -> Option<(navigator_report::Layout, usize)> {
        if state.city_info {
            return (state.prestige_mode || state.ownership_mode).then(|| {
                (
                    self.city_report_layout(),
                    navigator_report::city_rows(state).len(),
                )
            });
        }
        if state.poll_info {
            return None;
        }
        if state.player_info {
            return Some((self.finance_layout(), state.player.line_count()));
        }
        let (bounds, count) = if state.my_business {
            (self.owned_list(), state.owned_rows.len())
        } else {
            (self.list, state.rows.len())
        };
        Some((
            navigator_report::Layout {
                list: report_text::Layout { bounds },
                scrollbar: self.scrollbar,
            },
            count,
        ))
    }
    pub fn contains(&self, state: &Locator, p: [i32; 2]) -> bool {
        let p = p.map(|x| x as f32 * 0.5);
        state.city_people.is_some() && inside(p, [5.6, 53.6, 28.8, 76.8])
            || state.polls.is_some() && inside(p, [5.6, 125.6, 28.8, 148.8])
            || !state.player.players.is_empty() && inside(p, [5.6, 77.6, 28.8, 100.8])
            || state.saved_panels && inside(p, [5.6, 101.6, 28.8, 124.8])
            || state.body_open() && inside(p, [4.8, 4.8, self.bounds[2], self.bounds[3]])
    }
    /// The left panel's whole header strip (the title child of 41e1e8),
    /// including its icon and title text. It gives the control cursor only.
    pub fn header_strip_at(&self, p: [i32; 2]) -> bool {
        crate::cursor::control_hover(
            self.property_title_action_bounds,
            Some(p.map(|x| x as f32 * 0.5)),
        )
    }
    fn hit(&self, state: &Locator, p: [i32; 2]) -> Action {
        let p = p.map(|x| x as f32 * 0.5);
        if let Some(action) = state.side_icon_at(p) {
            return action;
        }
        if state.body_open() && state.city_info {
            if (state.prestige_mode || state.ownership_mode)
                && let Some(action) =
                    navigator_report::city_hit(state, &self.city_report_layout(), p)
            {
                return action;
            }
            if !state.prestige_mode && !state.ownership_mode && !state.rights_mode {
                if inside(p, self.people_arrow_bounds(false)) {
                    return Action::PeopleStep(false);
                }
                if inside(p, self.people_arrow_bounds(true)) {
                    return Action::PeopleStep(true);
                }
            }
            if let Some(action) = state.city_mode_at(&self.city_modes, p) {
                return action;
            }
        }
        if !state.body_open() || state.city_info || state.poll_info {
            return Action::None;
        }
        if state.player_info {
            for (position, player) in state.player_display_order().into_iter().enumerate() {
                if self
                    .city_modes
                    .buttons
                    .get(position)
                    .is_some_and(|b| inside(p, *b))
                {
                    return Action::PlayerSelect { player, position };
                }
            }
            if let Some(i) = self
                .player_period_rects()
                .iter()
                .position(|&b| inside(p, b))
            {
                return Action::PeriodStep(i != 0);
            }
            return self
                .finance_layout()
                .hit(p, state.player.line_count())
                .unwrap_or(Action::None);
        }
        for index in 0..3 {
            if inside(p, self.city_modes.buttons[index]) {
                return Action::Mode(index);
            }
        }
        let (bounds, count) = if state.my_business {
            (self.owned_list(), state.owned_rows.len())
        } else {
            (self.list, state.rows.len())
        };
        let layout = navigator_report::Layout {
            list: report_text::Layout { bounds },
            scrollbar: self.scrollbar,
        };
        if let Some(action) = layout.hit(p, count) {
            return action;
        }
        if state.my_business {
            if let Some(row) = layout
                .row_at(p)
                .and_then(|i| state.owned_rows.get(state.owned_scroll + i))
                && let Some(building) = row.building
            {
                return Action::OwnedBusiness(building);
            }
            return Action::None;
        }
        if let Some(row) = layout
            .row_at(p)
            .and_then(|i| state.rows.get(state.scroll + i))
            && row.kind != u32::MAX
        {
            return Action::Select(row.kind);
        }
        Action::None
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    None,
    Toggle,
    City,
    Poll,
    CityMode(u8),
    PeopleStep(bool),
    OwnershipBlock(usize),
    Player,
    PlayerSelect { player: usize, position: usize },
    PeriodStep(bool),
    Mode(usize),
    OwnedBusiness(usize),
    Select(u32),
    Scroll(i32),
    ScrollTrack,
}
fn click_action(action: Action) -> Option<Action> {
    (!matches!(
        action,
        Action::None | Action::Select(_) | Action::ScrollTrack
    ))
    .then_some(action)
}

#[test]
fn city_press_click_locator_buttons_and_hyperlinks_exclude_plain_rows_and_tracks() {
    for action in [
        Action::Toggle,
        Action::City,
        Action::Player,
        Action::Poll,
        Action::CityMode(0),
        Action::CityMode(1),
        Action::CityMode(2),
        Action::CityMode(3),
        Action::Mode(0),
        Action::Mode(1),
        Action::Mode(2),
        Action::PlayerSelect {
            player: 5,
            position: 2,
        },
        Action::PeopleStep(false),
        Action::PeopleStep(true),
        Action::PeriodStep(false),
        Action::PeriodStep(true),
        Action::OwnershipBlock(3),
        Action::OwnedBusiness(7),
        Action::Scroll(-1),
        Action::Scroll(1),
    ] {
        assert_eq!(click_action(action), Some(action));
    }
    for action in [Action::None, Action::Select(3), Action::ScrollTrack] {
        assert_eq!(click_action(action), None);
    }
}

impl Action {
    fn held_list(self) -> bool {
        matches!(self, Self::Select(_) | Self::Scroll(_) | Self::ScrollTrack)
    }
}

#[derive(Default, Clone, Copy)]
struct ListInput {
    down: bool,
    capture: Option<Action>,
    repeat: ui::ButtonRepeat,
}
impl ListInput {
    fn mouse(&mut self, action: Action, down: bool) -> Option<Action> {
        self.down = down;
        self.capture = None;
        self.repeat.cancel();
        // 0x443350/0x443360 capture buttons on press. Rows and tracks
        // remain free to repick until the first held sample.
        if down && matches!(action, Action::Scroll(_)) {
            self.capture = Some(action);
            self.repeat.press();
            Some(action)
        } else {
            if down && action != Action::None && !action.held_list() {
                self.capture = Some(action);
            }
            None
        }
    }
    fn service(&mut self, action: Action) -> Option<Action> {
        if !self.down {
            return None;
        }
        match self.capture {
            Some(origin @ Action::Scroll(_)) => {
                // 0x432360 gates scrolling over either physical arrow;
                // the captured child's counter advances at every service.
                let pulse = self.repeat.held();
                return (pulse && matches!(action, Action::Scroll(_))).then_some(origin);
            }
            Some(Action::ScrollTrack) => return Some(Action::ScrollTrack),
            Some(_) => return None,
            None => (),
        }
        match action {
            Action::Scroll(_) => {
                self.capture = Some(action);
                self.repeat.press();
                Some(action)
            }
            Action::ScrollTrack => {
                self.capture = Some(action);
                Some(action)
            }
            Action::Select(_) => Some(action),
            _ => None,
        }
    }
}
pub fn icon_tooltip(action: Action) -> Option<u32> {
    match action {
        Action::City => Some(1146),
        Action::Player => Some(1147),
        Action::Toggle => Some(1148),
        Action::Poll => Some(12),
        Action::CityMode(index) => [1150, 1151, 1152, 1153].get(usize::from(index)).copied(),
        _ => None,
    }
}
fn tutorial_control(action: Action) -> Option<u32> {
    match action {
        Action::City => Some(20),
        Action::Player => Some(21),
        Action::Toggle => Some(22),
        Action::Poll => Some(23),
        Action::CityMode(index) => Some(24 + u32::from(index)),
        Action::Mode(index) if index < 3 => Some(24 + index as u32),
        Action::OwnedBusiness(_) => Some(30),
        Action::Select(_) => Some(31),
        Action::PlayerSelect { position, .. } if position < 6 => Some(24 + position as u32),
        _ => None,
    }
}
// 0x411860 separates list selection from the tab/button tutorial producers.
fn tutorial_event(action: Action) -> Option<u32> {
    match action {
        Action::Select(_) => None,
        _ => tutorial_control(action),
    }
}
pub struct Locator {
    activity: activity::View,
    strategic_state: Option<strategic::State>,
    saved_panels: bool,
    catalog: Option<BusinessCatalog>,
    pub city_info: bool,
    city_people: Option<crate::city_people::Report>,
    people_mode: usize,
    people_white: bool,
    polls: Option<[openmt2001::consumer_poll::Poll; 52]>,
    poll_category: Option<usize>,
    world_hover_category: Option<usize>,
    bracket_visible: bool,
    poll_info: bool,
    pub ownership: Option<crate::city_ownership::Ownership>,
    ownership_mode: bool,
    pub rights: Option<crate::city_rights::Rights>,
    rights_mode: bool,
    pub prestige: Option<crate::city_prestige::Prestige>,
    prestige_mode: bool,
    ownership_scroll: usize,
    prestige_scroll: usize,
    city_selection: [Option<usize>; 2],
    animation_tick: u32,
    hover_tick: u32,
    city_visible_rows: usize,
    pending_category: Option<usize>,
    player_info: bool,
    player: crate::player_info::State,
    commodity: bool,
    my_business: bool,
    owned_rows: Vec<OwnedRow>,
    owned_scroll: usize,
    owned_eligible: [bool; 52],
    other_rows: Vec<Row>,
    other_selected: Option<u32>,
    other_scroll: usize,
    rows: Vec<Row>,
    pub open: bool,
    selected: Option<u32>,
    scroll: usize,
    pressed: Option<Action>,
    list_input: ListInput,
    hover: Option<Action>,
    tutorial_activated: Option<u32>,
    flash_tick: u32,
    pub dirty: bool,
    pub prepared: Option<PreparedScene>,
}
// An offset is meaningful only while its anchor identity still exists.
fn remap_scroll<T, K: PartialEq>(
    old: &[T],
    offset: usize,
    new: &[T],
    visible: usize,
    key: impl Fn(&T) -> K,
) -> usize {
    old.get(offset)
        .and_then(|anchor| {
            let mut matches = new
                .iter()
                .enumerate()
                .filter(|(_, r)| key(r) == key(anchor));
            let first = matches.next()?.0;
            matches.next().is_none().then_some(first)
        })
        .unwrap_or(0)
        .min(openmt2001::frontend_list::rich_scroll_maximum(
            new.len(),
            visible,
        ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MapLayers {
    labels_and_icons: bool,
    citizen_dots: bool,
    footprints: bool,
    locate_highlight: bool,
    /// 0x410ee0 stores the home group as the Poll page's highlight key.
    poll_highlight: bool,
}

impl Locator {
    fn map_layers(&self) -> MapLayers {
        let open = self.body_open();
        // 0x42a71a..0x42a752 shares labels/icons and residents across pages;
        // 0x411b65 / 0x411c28 / 0x411c48 change report overlays only.
        // 0x4109f0 enables footprints on all three Locator tabs, 0x41109f
        // enables them on Poll, and 0x4110e5 enables them on Player Info.
        MapLayers {
            labels_and_icons: open,
            citizen_dots: open,
            // 0x410260 clears the flag; 0x4105a0 enables it only for
            // City Information modes 0 (People) and 2 (Building Rights).
            footprints: open && !(self.city_info && (self.prestige_mode || self.ownership_mode)),
            // 0x410260 clears business/commodity keys; 0x411960..0x411977
            // limits the owned-business selection to the first Locator tab.
            locate_highlight: open && !self.city_info && !self.player_info && !self.poll_info,
            poll_highlight: open && self.poll_info && !self.city_info && !self.player_info,
        }
    }

    fn city_icon_background<'a>(
        &self,
        backgrounds: &'a [Surface; 4],
        action: Action,
    ) -> &'a Surface {
        // 40d067 initially toggles City Information; 411ace..411b23
        // keeps the current tab on and clears the other three on selection.
        // 44316f..443185 gives its toggled image priority over press/hover.
        let selected = self.body_open()
            && match action {
                Action::City => self.city_info,
                Action::Player => self.player_info,
                Action::Toggle => !self.city_info && !self.player_info && !self.poll_info,
                Action::Poll => self.poll_info,
                _ => false,
            };
        &backgrounds[if selected {
            3
        } else if self.hover == Some(action) {
            if self.pressed == Some(action) { 1 } else { 2 }
        } else {
            0
        }]
    }
    /// Observe the session clock at an interface update, never render wall time.
    /// 4b7770 samples global822d40, including while game time is paused.
    pub fn observe_flash_tick(&mut self, tick: u32) {
        if flash_white(tick) != flash_white(self.flash_tick)
            || (self.poll_marker_category().is_some()
                && poll_marker_alpha(tick) != poll_marker_alpha(self.flash_tick))
        {
            self.dirty = true;
        }
        self.flash_tick = tick;
    }
    /// 0x40fa00 tab 3 draws the marker while the player's poll was taken and
    /// the page's poll guard is valid; 0x411d00 sets both for any clicked
    /// block, and 0x48b030 takes the poll even when nobody lives there.
    fn poll_marker_category(&self) -> Option<usize> {
        if !(self.body_open() && self.poll_info) {
            return None;
        }
        let category = self.poll_category?;
        self.polls.as_ref()?.get(category).map(|_| category)
    }
    fn white_people(&self, report_mode: u32) -> bool {
        if let Some(state) = &self.strategic_state {
            return if self.city_info {
                matches!(report_mode, 2..=4)
            } else {
                state.marker_mode == 0
            };
        }
        self.people_white
    }
    pub(crate) fn navigation_report_mode(&self) -> u32 {
        if let Some(state) = &self.strategic_state {
            return state.report_mode;
        }
        if self.poll_info {
            1
        } else if self.city_info {
            if self.prestige_mode {
                2
            } else if self.rights_mode {
                4
            } else if self.ownership_mode {
                3
            } else {
                0
            }
        } else {
            0
        }
    }
    /// Apply only presentation choices to a fully attached authoritative snapshot.
    pub fn retain_ui_from(
        &mut self,
        old: &Self,
        assets: &Assets,
        old_scene: &Scene,
        scene: &Scene,
    ) -> Result<(), String> {
        self.retain_refresh_ui_from(
            old,
            assets.refresh_extents(),
            &old_scene.inspection_buildings,
            &scene.inspection_buildings,
        )
    }
    pub fn retain_refresh_ui_from(
        &mut self,
        old: &Self,
        extents: [usize; 2],
        old_scene: &[openmt2001::render_scene::InspectionBuilding],
        scene: &[openmt2001::render_scene::InspectionBuilding],
    ) -> Result<(), String> {
        // A building row is identified by its runtime slot, not its scene index.
        let owned_key = |row: &OwnedRow,
                         scene: &[openmt2001::render_scene::InspectionBuilding]|
         -> Option<(bool, usize)> {
            match row.building {
                Some(index) => scene.get(index)?.runtime_slot.map(|slot| (true, slot)),
                None if row.label != u32::MAX => Some((false, row.label as usize)),
                None => None,
            }
        };
        let anchor = old
            .owned_rows
            .get(old.owned_scroll)
            .and_then(|r| owned_key(r, old_scene));
        let scroll = anchor
            .and_then(|key| {
                self.owned_rows
                    .iter()
                    .position(|r| owned_key(r, scene) == Some(key))
            })
            .unwrap_or(0)
            .min(openmt2001::frontend_list::rich_scroll_maximum(
                self.owned_rows.len(),
                extents[1],
            ));
        self.retain_ui_choices(old, extents[0], extents[1])?;
        self.owned_scroll = scroll;
        // Only a runtime building identity can carry a row press into a new scene.
        if let Some(Action::OwnedBusiness(index)) = old.pressed {
            self.pressed = old_scene.get(index).and_then(|building| {
                let slot = building.runtime_slot?;
                let index = scene.iter().position(|b| {
                    b.runtime_slot == Some(slot) && b.category == building.category
                })?;
                self.valid_press(Action::OwnedBusiness(index), extents[0], extents[1])
            });
        }
        Ok(())
    }

    fn retain_ui_choices(
        &mut self,
        old: &Self,
        visible: usize,
        owned_visible: usize,
    ) -> Result<(), String> {
        self.activity = old.activity.clone();
        self.flash_tick = old.flash_tick;
        let (slot, retained) = old.player.roster_selection(
            &self.player.records,
            self.player.current.or(old.player.current),
        );
        let selected = slot
            .and_then(|slot| self.player.players.iter().position(|&p| p == slot))
            .unwrap_or(0);
        self.player.rows = self
            .player
            .players
            .get(selected)
            .map(|&slot| crate::player_info::report(&self.player.records[slot], old.player.today))
            .transpose()?
            .unwrap_or_default();
        self.player.selected = selected;
        self.player.today = old.player.today;
        self.player.scroll = if retained {
            old.player
                .scroll
                .min(openmt2001::frontend_list::rich_scroll_maximum(
                    self.player.line_count(),
                    self.player.visible_rows,
                ))
        } else {
            0
        };

        self.open = old.open;
        self.city_info = old.city_info && self.city_people.is_some();
        self.poll_info = old.poll_info && self.polls.is_some();
        self.player_info = old.player_info && !self.player.players.is_empty();
        self.people_mode = old.people_mode.min(3);
        self.people_white = old.people_white;
        self.ownership_mode = old.ownership_mode && self.ownership.is_some();
        self.rights_mode = old.rights_mode && self.rights.is_some();
        self.prestige_mode = old.prestige_mode && self.prestige.is_some();
        self.my_business = old.my_business;
        if self.commodity != old.commodity {
            std::mem::swap(&mut self.rows, &mut self.other_rows);
        }
        self.commodity = old.commodity;
        self.selected = old
            .selected
            .filter(|id| self.rows.iter().any(|r| r.kind == *id));
        self.other_selected = old
            .other_selected
            .filter(|id| self.other_rows.iter().any(|r| r.kind == *id));
        self.scroll = remap_scroll(&old.rows, old.scroll, &self.rows, visible, |r| r.kind);
        self.other_scroll = remap_scroll(
            &old.other_rows,
            old.other_scroll,
            &self.other_rows,
            visible,
            |r| r.kind,
        );
        // Owned building indices belong to different scenes. Anchor only to the
        // preceding category header; do not copy a building or its numeric index.
        self.owned_scroll = old
            .owned_rows
            .iter()
            .take(old.owned_scroll.saturating_add(1))
            .rposition(|r| r.label & 0x8000_0000 != 0 && r.label != u32::MAX)
            .and_then(|i| {
                self.owned_rows
                    .iter()
                    .position(|r| r.label == old.owned_rows[i].label && r.building.is_none())
            })
            .unwrap_or(0)
            .min(openmt2001::frontend_list::rich_scroll_maximum(
                self.owned_rows.len(),
                owned_visible,
            ));
        // 0x4308d0 / 0x432600 retain numeric origins while the lists rebuild.
        // Selection identities are independent of each list's scroll offset.
        self.prestige_scroll = old.prestige_scroll;
        self.ownership_scroll = old.ownership_scroll;
        self.clamp_city_scroll();
        self.city_selection = old.city_selection;
        self.animation_tick = old.animation_tick;
        self.hover_tick = old.hover_tick;
        self.pending_category = None;
        self.poll_category = old.poll_category;
        self.world_hover_category = old.world_hover_category;
        self.bracket_visible = old.bracket_visible;
        // 0x443360 keeps a child's armed latch until release or cancellation.
        // Snapshot replacement is not a mouse release. Scene indices are remapped
        // separately by retain_refresh_ui_from, never copied as identities.
        self.pressed = old.pressed.and_then(|action| match action {
            Action::OwnedBusiness(_) => None,
            Action::Scroll(_) | Action::ScrollTrack
                if self.navigation_report_mode() != old.navigation_report_mode()
                    || (self.city_info, self.player_info, self.poll_info)
                        != (old.city_info, old.player_info, old.poll_info) =>
            {
                None
            }
            _ => self.valid_press(action, visible, owned_visible),
        });
        self.list_input = if self.pressed.is_some() {
            old.list_input
        } else {
            ListInput::default()
        };
        self.hover = None;
        self.tutorial_activated = None;
        self.prepared = None;
        self.dirty = true;
        Ok(())
    }

    fn valid_press(&self, action: Action, visible: usize, owned_visible: usize) -> Option<Action> {
        let locator = self.body_open() && !self.city_info && !self.player_info && !self.poll_info;
        let city = self.body_open() && self.city_info;
        let finance = self.body_open() && self.player_info;
        let enabled = match action {
            Action::None => false,
            Action::City => self.city_people.is_some(),
            Action::Player => !self.player.players.is_empty(),
            Action::Toggle => self.saved_panels,
            Action::Poll => self.polls.is_some(),
            Action::CityMode(mode) => {
                city && match mode {
                    0 => true,
                    1 => self.prestige.is_some(),
                    2 => self.rights.is_some(),
                    3 => self.ownership.is_some(),
                    _ => false,
                }
            }
            Action::PeopleStep(_) => {
                city && !self.prestige_mode && !self.rights_mode && !self.ownership_mode
            }
            Action::OwnershipBlock(category) => {
                city && navigator_report::city_rows(self)
                    .contains(&navigator_report::CityRow::Block(category))
            }
            Action::PlayerSelect { player, .. } => {
                return finance
                    .then(|| {
                        self.player_display_order()
                            .iter()
                            .position(|&p| p == player)
                    })
                    .flatten()
                    .map(|position| Action::PlayerSelect { player, position });
            }
            Action::PeriodStep(_) => finance,
            Action::Mode(mode) => locator && mode < 3,
            Action::OwnedBusiness(index) => {
                locator
                    && self.my_business
                    && self.owned_rows.iter().any(|r| r.building == Some(index))
            }
            Action::Select(kind) => {
                locator
                    && !self.my_business
                    && self.rows.iter().any(|r| r.kind == kind && kind != u32::MAX)
            }
            Action::Scroll(_) | Action::ScrollTrack => {
                if city && (self.prestige_mode || self.ownership_mode) {
                    navigator_report::city_rows(self).len() >= self.city_visible_rows
                } else if finance {
                    self.player.line_count() >= self.player.visible_rows
                } else if locator && self.my_business {
                    self.owned_rows.len() >= owned_visible
                } else {
                    locator && self.rows.len() >= visible
                }
            }
        };
        enabled.then_some(action)
    }

    #[cfg(test)]
    fn latch_action(&mut self, action: Action, down: bool) -> Option<Action> {
        if down {
            self.pressed = Some(action);
            None
        } else {
            (self.pressed.take() == Some(action)).then_some(action)
        }
    }

    // 0x40d779 creates these four visual action children via 0x43ed20.
    // The same admission supplies clicks and hover, including a closed body.
    fn side_icon_at(&self, p: [f32; 2]) -> Option<Action> {
        if self.polls.is_some() && inside(p, [5.6, 125.6, 28.8, 148.8]) {
            return Some(Action::Poll);
        }
        if self.city_people.is_some() && inside(p, [5.6, 53.6, 28.8, 76.8]) {
            return Some(Action::City);
        }
        if !self.player.players.is_empty() && inside(p, [5.6, 77.6, 28.8, 100.8]) {
            return Some(Action::Player);
        }
        if self.saved_panels && inside(p, [5.6, 101.6, 28.8, 124.8]) {
            return Some(Action::Toggle);
        }
        None
    }
    /// Whether the City View body (and so its header strip) is showing.
    pub fn header_visible(&self) -> bool {
        self.body_open()
    }
    pub fn enabled_cursor_hover(&self, assets: &Assets, point: Option<[i32; 2]>) -> bool {
        point.is_some_and(|p| assets.hit(self, p) != Action::None)
    }
    pub fn click_target(&self, assets: &Assets, point: Option<[i32; 2]>) -> Option<Action> {
        point.and_then(|p| click_action(assets.hit(self, p)))
    }

    pub fn city_mode_at(&self, layout: &ui::MppModes, point: [f32; 2]) -> Option<Action> {
        if !self.body_open() || !self.city_info {
            return None;
        }
        [
            true,
            self.prestige.is_some(),
            self.rights.is_some(),
            self.ownership.is_some(),
        ]
        .into_iter()
        .zip(layout.buttons)
        .position(|(available, bounds)| available && inside(point, bounds))
        .map(|index| Action::CityMode(index as u8))
    }
    ///40d8f2 stores the orange descriptor IDs; 410dbd..410e87 installs
    ///533788's four City Information identifiers in the green children +34.
    ///Both use the same hit test as their visible controls.
    pub fn icon_tooltip_at(&self, assets: &Assets, point: [i32; 2]) -> Option<u32> {
        icon_tooltip(assets.hit(self, point))
    }
    pub fn player_hint_at(&self, assets: &Assets, point: [i32; 2]) -> Option<(usize, &[u8])> {
        self.player_hint(assets.hit(self, point))
    }
    fn player_hint(&self, action: Action) -> Option<(usize, &[u8])> {
        let Action::PlayerSelect { position, .. } = action else {
            return None;
        };
        // 0x410823..41083a assigns names to consecutive actual buttons in
        // active roster order, independently of 0x40f1d0's current-first portraits.
        let record = self
            .player
            .records
            .iter()
            .filter(|p| p[0xc] != 0)
            .nth(position)?;
        let name = &record[0x154..];
        let end = name.iter().position(|&b| b == 0)?;
        (end != 0).then_some((position, &name[..end]))
    }
    pub fn tutorial_control_at(&self, assets: &Assets, p: Option<[i32; 2]>) -> Option<u32> {
        p.and_then(|point| tutorial_control(assets.hit(self, point)))
    }
    pub fn tutorial_control_pressed(&self) -> bool {
        self.pressed.and_then(tutorial_control).is_some()
    }
    /// Original4138b0 walks eligible blocks then their linked buildings, keeping
    /// only businesses owned by the current manager (462ae0).
    pub fn refresh_scene(&mut self, scene: &Scene) {
        self.refresh_scene_buildings(&scene.inspection_buildings);
    }
    pub fn refresh_scene_buildings(&mut self, buildings: &[InspectionBuilding]) {
        if self.strategic_state.is_some() {
            return;
        } //owned rows update in the synchronous native callback
        self.refresh_owned_buildings(buildings);
    }
    fn refresh_owned_buildings(&mut self, buildings: &[InspectionBuilding]) {
        if self.refresh_activity_owned(buildings) {
            return;
        }
        let mut rows = Vec::new();
        // 0x4138b0 follows building+44, even after a lower pool slot is reused.
        let mut ordered: Vec<_> = buildings.iter().enumerate().collect();
        ordered.sort_by_key(|(_, building)| building.category_position);
        if let Some(current) = self.player.current {
            for category in 0..52 {
                if !self.owned_eligible[category] {
                    continue;
                }
                let mut group = Vec::new();
                for &(index, building) in &ordered {
                    if building.category != category {
                        continue;
                    }
                    let record = building
                        .business()
                        .map(|business| &business.record)
                        .or_else(|| {
                            building
                                .initialized_apartment
                                .as_ref()
                                .map(|business| &business.record)
                        });
                    if let Some(record) = record
                        && usize::from(record[0xa]) == current + 1
                    {
                        group.push(OwnedRow {
                            label: self
                                .catalog
                                .as_ref()
                                .and_then(|catalog| {
                                    catalog
                                        .rows()
                                        .get(u32::from_le_bytes(record[4..8].try_into().unwrap())
                                            as usize)
                                })
                                .map(|row| u32::from_le_bytes(row[8..12].try_into().unwrap()))
                                .unwrap_or(u32::MAX),
                            building: Some(index),
                        });
                    }
                }
                if !group.is_empty() {
                    rows.push(OwnedRow {
                        label: 0x8000_0000 | category as u32,
                        building: None,
                    });
                    rows.extend(group);
                    rows.push(OwnedRow {
                        label: u32::MAX,
                        building: None,
                    });
                }
            }
        }
        if rows.is_empty() {
            rows.push(OwnedRow {
                label: 1136,
                building: None,
            });
        }
        self.update_owned_rows(rows);
    }

    fn update_owned_rows(&mut self, rows: Vec<OwnedRow>) {
        if self.owned_rows != rows {
            self.owned_rows = rows;
            self.owned_scroll = self
                .owned_scroll
                .min(self.owned_rows.len().saturating_sub(1));
            if let Some(Action::OwnedBusiness(index)) = self.pressed
                && !self.owned_rows.iter().any(|r| r.building == Some(index))
            {
                self.pressed = None;
                self.list_input = ListInput::default();
            }
            self.dirty = true;
        }
    }
    fn player_display_order(&self) -> Vec<usize> {
        let current = self.player.current.or_else(|| {
            self.rights
                .as_ref()
                .map(|r| usize::from(r.owner_number) - 1)
        });
        let mut active = vec![false; self.player.players.iter().max().map_or(0, |p| p + 1)];
        for &p in &self.player.players {
            active[p] = true;
        }
        crate::player_info::player_order(&active, current)
    }
    pub fn attach_rights(&mut self, rights: Option<crate::city_rights::Rights>) {
        self.rights = rights;
        self.dirty = true;
    }
    pub fn attach_players(&mut self, mut players: crate::player_info::State) {
        players.set_visible_rows(self.player.visible_rows);
        self.player = players;
        self.dirty = true;
    }
    pub fn apply_financial_snapshot(
        &mut self,
        snapshot: crate::player_info::Snapshot,
    ) -> Result<(), String> {
        if self.player.apply_snapshot(snapshot)? {
            self.dirty = true;
        }
        Ok(())
    }
    pub fn financial_records(&self) -> &[[u8; 440]] {
        &self.player.records
    }
    fn city_scroll(&self) -> usize {
        if self.prestige_mode {
            self.prestige_scroll
        } else {
            self.ownership_scroll
        }
    }
    fn city_scroll_mut(&mut self) -> &mut usize {
        if self.prestige_mode {
            &mut self.prestige_scroll
        } else {
            &mut self.ownership_scroll
        }
    }
    fn clamp_city_scroll(&mut self) {
        self.prestige_scroll =
            self.prestige_scroll
                .min(openmt2001::frontend_list::rich_scroll_maximum(
                    self.prestige.as_ref().map_or(0, |report| report.rows.len()),
                    self.city_visible_rows,
                ));
        self.ownership_scroll =
            self.ownership_scroll
                .min(openmt2001::frontend_list::rich_scroll_maximum(
                    self.ownership.as_ref().map_or(0, |report| {
                        report
                            .groups
                            .iter()
                            .map(|group| 1 + group.len().max(1))
                            .sum::<usize>()
                    }),
                    self.city_visible_rows,
                ));
    }
    pub fn attach_prestige(&mut self, report: Option<crate::city_prestige::Prestige>) {
        self.prestige = report;
        self.clamp_city_scroll();
        self.dirty = true;
    }
    pub fn take_category_selection(&mut self) -> Option<usize> {
        self.pending_category.take()
    }
    pub fn attach_ownership(&mut self, report: Option<crate::city_ownership::Ownership>) {
        self.ownership = report;
        self.clamp_city_scroll();
        self.dirty = true;
    }
    pub fn attach_polls(&mut self, polls: Option<[openmt2001::consumer_poll::Poll; 52]>) {
        self.polls = polls;
        self.dirty = true;
    }
    pub fn poll_active(&self) -> bool {
        self.poll_info
    }
    pub fn poll_entry_clears_selection(&self) -> bool {
        !self.poll_info
            && self
                .strategic_state
                .as_ref()
                .is_none_or(|s| s.poll_phase == 0)
    }
    /// The native strategic owner publishes its own selected property.
    pub fn sync_poll_selection(&mut self, category: Option<usize>) {
        if self.poll_info && self.strategic_state.is_none() {
            self.select_poll_category(category);
        }
    }
    pub fn select_poll_category(&mut self, category: Option<usize>) {
        if self.poll_category != category {
            self.poll_category = category;
            self.dirty |= self.poll_info;
        }
    }
    pub fn pointer(&mut self, assets: &Assets, point: Option<[i32; 2]>) {
        if self.activity.pointer != point && self.strategic_state.is_none() {
            self.activity.pointer = point;
            self.activity.refreshed = true;
        }
        let hover = point.map(|p| assets.hit(self, p)).filter(|a| {
            matches!(
                a,
                Action::City
                    | Action::Player
                    | Action::Toggle
                    | Action::Poll
                    | Action::CityMode(_)
                    | Action::PeopleStep(_)
                    | Action::PeriodStep(_)
                    | Action::PlayerSelect { .. }
                    | Action::Mode(_)
                    | Action::OwnedBusiness(_)
                    | Action::OwnershipBlock(_)
                    | Action::Scroll(_)
                    | Action::ScrollTrack
            )
        });
        if hover != self.hover {
            self.hover = hover;
            self.dirty = true;
        }
    }
    pub fn attach_people(&mut self, report: crate::city_people::Report) {
        self.city_people = Some(report);
        self.city_info = true;
        self.player_info = false;
        self.open = true;
        self.dirty = true;
    }
    pub fn apply_people_markers(&mut self, markers: Vec<crate::people_markers::Marker>) {
        let report = self
            .city_people
            .get_or_insert_with(|| crate::city_people::Report {
                initialized: false,
                rows: vec![],
                markers: vec![],
            });
        if report.markers != markers {
            report.markers = markers;
            self.dirty = true;
        }
    }
    pub fn resident_markers(&self) -> &[crate::people_markers::Marker] {
        self.city_people
            .as_ref()
            .map_or(&[], |report| report.markers.as_slice())
    }
    pub fn apply_people_rows(&mut self, rows: Vec<crate::city_people::Row>) {
        if let Some(report) = &mut self.city_people
            && report.rows != rows
        {
            report.rows = rows;
            self.dirty = true;
        }
    }

    #[cfg(test)]
    fn matches(&self, scene: &Scene) -> Vec<usize> {
        scene
            .inspection_buildings
            .iter()
            .enumerate()
            .filter_map(|(i, b)| {
                (b.business().is_some_and(|b| {
                    if self.commodity {
                        self.selected.is_some_and(|id| {
                            id < 32
                                && self
                                    .catalog
                                    .as_ref()
                                    .or(scene.saved_business_catalog.as_ref())
                                    .and_then(|c| c.rows().get(b.business_type as usize))
                                    .is_some_and(|r| {
                                        u32::from_le_bytes(r[0x70..0x74].try_into().unwrap())
                                            & (1 << id)
                                            != 0
                                    })
                        })
                    } else {
                        Some(b.business_type) == self.selected
                    }
                }))
                .then_some(i)
            })
            .collect()
    }
    /// 0x43c8e0 delivers wheel phases to the current list or its indicator.
    pub fn scroll_at(&mut self, assets: &Assets, point: Option<[i32; 2]>, delta: i32) {
        if self.body_open()
            && !self.list_input.down
            && let Some(point) = point
            && let Some((layout, count)) = assets.active_list(self)
        {
            let point = point.map(|v| v as f32 * 0.5);
            if inside(point, layout.list.bounds) || inside(point, layout.scrollbar) {
                self.apply_list_action(&layout, count, Action::Scroll(delta), None);
            }
        }
    }
    pub fn scroll(&mut self, assets: &Assets, delta: i32) {
        if let Some((layout, count)) = assets.active_list(self) {
            self.apply_list_action(&layout, count, Action::Scroll(delta), None);
        }
    }
    fn apply_list_action(
        &mut self,
        layout: &navigator_report::Layout,
        count: usize,
        action: Action,
        point: Option<[i32; 2]>,
    ) {
        if let Action::Select(kind) = action {
            self.dirty |= self.selected != Some(kind);
            self.selected = Some(kind);
            self.retain_strategic_action(action);
            // 0x431c90 sends selection event28 on held passes. 0x411860
            // retains that choice without calling the tutorial dispatcher.
            return;
        }
        let offset = if self.city_info {
            self.city_scroll_mut()
        } else if self.player_info {
            &mut self.player.scroll
        } else if self.my_business {
            &mut self.owned_scroll
        } else {
            &mut self.scroll
        };
        let previous = *offset;
        match action {
            Action::Scroll(delta) => {
                *offset = offset
                    .saturating_add_signed(delta as isize)
                    .min(layout.maximum(count));
            }
            Action::ScrollTrack => {
                if let Some(point) = point {
                    *offset = layout.selection(point[1] as f32 * 0.5, count);
                }
            }
            _ => return,
        }
        self.dirty |= previous != *offset;
    }
    /// One phase5 input service, including when the pointer is stationary.
    pub fn service_held(&mut self, assets: &Assets, point: Option<[i32; 2]>) {
        // 0x432360 starts track capture on phase 5. ListInput preserves
        // that ownership, or the pressed arrow, after sampling this hit.
        let action = point.map_or(Action::None, |p| assets.hit(self, p));
        if let Some(action) = self.list_input.service(action)
            && let Some((layout, count)) = assets.active_list(self)
        {
            self.apply_list_action(&layout, count, action, point);
        }
    }
    /// Badge phase is 822d40; list hover phase is the separate 822d38 counter.
    pub fn observe_animation_ticks(&mut self, tick: u32, hover_tick: u32) {
        if self.animation_tick != tick || self.hover_tick != hover_tick {
            self.animation_tick = tick;
            self.hover_tick = hover_tick;
            self.dirty |=
                self.city_info && (self.rights_mode || self.prestige_mode || self.ownership_mode);
        }
    }
    /// Lists use held input; other controls require matching press/release targets.
    pub fn mouse(
        &mut self,
        assets: &Assets,
        scene: &Scene,
        p: Option<[i32; 2]>,
        pressed: bool,
    ) -> Option<usize> {
        self.refresh_scene(scene);
        self.mouse_input(assets, p, pressed)
    }

    fn mouse_input(
        &mut self,
        assets: &Assets,
        p: Option<[i32; 2]>,
        pressed: bool,
    ) -> Option<usize> {
        self.tutorial_activated = None;
        self.activity.refreshed |= self.strategic_state.is_none();
        self.pointer(assets, p);
        let action = p.map(|p| assets.hit(self, p)).unwrap_or(Action::None);
        self.dirty = true;
        let action = self.mouse_action(action, pressed)?;
        if action.held_list() {
            if let Some((layout, count)) = assets.active_list(self) {
                self.apply_list_action(&layout, count, action, p);
            }
            return None;
        }
        // 0x40d080 creates the side icons as tab children (descriptor 0x53373c
        // names the City icon). 0x411860 returns before parent/tutorial effects
        // for the active tab. Parent visibility belongs to 0x43bf70 separately.
        let active_tab = match action {
            Action::City => self.city_info,
            Action::Player => self.player_info,
            Action::Poll => self.poll_info,
            Action::Toggle => !self.city_info && !self.player_info && !self.poll_info,
            _ => false,
        };
        if active_tab {
            return None;
        }
        self.tutorial_activated = tutorial_event(action);
        match action {
            Action::OwnershipBlock(category) => {
                // 0x430a70 retains the list index before the parent event28.
                let row = navigator_report::city_rows(self)
                    .iter()
                    .position(|row| *row == navigator_report::CityRow::Block(category));
                if let (Some(owner), Some(row)) = (&mut self.strategic_state, row) {
                    if self.prestige_mode {
                        owner.prestige_selection = row as i32;
                    } else {
                        owner.ownership_selection = row as i32;
                    }
                }
                self.city_selection[usize::from(self.ownership_mode)] = Some(category);
                self.pending_category = Some(category);
            }
            Action::PeopleStep(right) => {
                self.people_mode = crate::people_markers::step(self.people_mode, right);
                self.people_white = false;
            }
            Action::CityMode(ownership) => {
                self.people_white = ownership != 0;
                // 0x410bc0 -> 0x4105c7: even the active People tab resets.
                if ownership == 0 {
                    self.people_mode = 0;
                }
                self.rights_mode = ownership == 2;
                self.ownership_mode = ownership == 3;
                self.prestige_mode = ownership == 1;
                self.clamp_city_scroll();
            }
            Action::Poll => {
                // 0x410ee0 waits for a new property request at phase zero.
                if self.poll_entry_clears_selection() {
                    self.poll_category = None;
                    if let Some(owner) = &mut self.strategic_state {
                        owner.field460 = u32::MAX;
                    }
                }
                self.open = true;
                self.poll_info = true;
                self.city_info = false;
                self.player_info = false;
            }
            Action::Toggle => {
                self.open = true;
                self.poll_info = false;
                self.player_info = false;
                self.city_info = false;
            }
            Action::City => {
                // 0x410ee0 re-applies the retained City page on a tab change.
                // Showing the existing panel (0x40f550) does not do this.
                if !self.city_info {
                    self.people_white =
                        self.prestige_mode || self.rights_mode || self.ownership_mode;
                }
                if !self.city_info
                    && !self.prestige_mode
                    && !self.rights_mode
                    && !self.ownership_mode
                {
                    self.people_mode = 0;
                }
                self.poll_info = false;
                self.open = true;
                self.city_info = true;
                self.player_info = false;
            }
            Action::Player => {
                self.poll_info = false;
                self.open = true;
                self.player_info = true;
                self.city_info = false;
                if let Err(e) = self.player.refresh() {
                    eprintln!("Player report: {e}");
                    self.player.rows.clear();
                }
            }
            Action::PlayerSelect { player, .. } => {
                if let Some(position) = self.player.players.iter().position(|&p| p == player) {
                    self.player.selected = position;
                    if let Err(e) = self.player.refresh() {
                        eprintln!("Player report: {e}");
                        self.player.rows.clear();
                    }
                }
            }
            Action::PeriodStep(_) => {
                self.player.today = !self.player.today;
                if let Err(e) = self.player.refresh() {
                    eprintln!("Player report: {e}");
                    self.player.rows.clear();
                }
            }
            Action::OwnedBusiness(building) => {
                if self
                    .owned_rows
                    .iter()
                    .any(|row| row.building == Some(building))
                {
                    self.tutorial_activated = Some(6);
                    return Some(building);
                }
            }
            Action::Mode(index) => {
                self.my_business = index == 0;
                let commodity = index == 2;
                if index != 0 && self.commodity != commodity {
                    self.commodity = commodity;
                    std::mem::swap(&mut self.rows, &mut self.other_rows);
                    std::mem::swap(&mut self.selected, &mut self.other_selected);
                    std::mem::swap(&mut self.scroll, &mut self.other_scroll);
                }
            }
            Action::Select(_) | Action::Scroll(_) | Action::ScrollTrack => unreachable!(),
            Action::None => (),
        }
        self.retain_strategic_action(action);
        self.dirty = true;
        None
    }
    fn mouse_action(&mut self, action: Action, pressed: bool) -> Option<Action> {
        self.dirty |= pressed || self.pressed.is_some();
        let retained_list = self.list_input.capture.is_some_and(Action::held_list);
        let list_action = self.list_input.mouse(action, pressed);
        if pressed {
            self.pressed = Some(action);
            return list_action;
        }
        let captured = self.pressed.take();
        (!retained_list && captured == Some(action) && !action.held_list()).then_some(action)
    }
    pub fn cancel_press(&mut self) {
        self.dirty |= self.pressed.is_some() || self.hover.is_some();
        self.pressed = None;
        self.list_input = ListInput::default();
        self.hover = None;
    }
    pub fn pressed(&self) -> bool {
        self.pressed.is_some()
    }
    pub fn take_tutorial_control(&mut self) -> Option<u32> {
        self.tutorial_activated.take()
    }
}
fn commodity_rows(
    rows: &[[u8; 28]; 32],
    order: &[u32; 32],
    memberships: [u32; 5],
) -> Result<Vec<Row>, String> {
    let mut seen = [false; 32];
    for &i in order {
        let s = seen
            .get_mut(i as usize)
            .ok_or("commodity order leaves catalog")?;
        if *s {
            return Err("duplicate commodity order".into());
        }
        *s = true;
    }
    let mut out = vec![];
    for (group, title) in [(1, 1526), (2, 1527)] {
        if !out.is_empty() {
            out.push(Row {
                label: u32::MAX,
                kind: u32::MAX,
            });
        }
        out.push(Row {
            label: title,
            kind: u32::MAX,
        });
        for &i in order {
            let row = &rows[i as usize];
            if row[0x10] == 1 && memberships[group] & (1 << i) != 0 {
                out.push(Row {
                    label: u32::from_le_bytes(row[4..8].try_into().unwrap()),
                    kind: i,
                });
            }
        }
    }
    Ok(out)
}
fn paint_poll_caption(
    pages: &mut [Surface],
    tab: &[u8],
    text: &[u8],
    bounds: [f32; 4],
    color: u32,
) -> Result<(), String> {
    report_text::paint_title(pages, tab, bounds, text, report_text::Align::Middle, color)?;
    Ok(())
}

// 40e320/40e4f0/40e830 select font3. 430d8f paints row bands before
// text at 430b50; the shared layout and scrollbar also serve City/Player Info.
#[allow(clippy::too_many_arguments)]
fn paint_locate_row(
    pages: &mut [Surface],
    tab: &[u8],
    solid: &mut Surface,
    layout: &report_text::Layout,
    row: usize,
    text: &[u8],
    heading: bool,
    selected: bool,
    palette: &[u32; 18],
) -> Result<(), String> {
    if heading {
        solid.rect(layout.heading(row), [palette[17]; 4]);
    } else if selected {
        solid.rect(
            type_selection_bounds(layout.bounds, row, report_text::ROW_PITCH),
            [0xff288be1; 4],
        );
    }
    let mut bounds = layout.line(row, false);
    bounds[3] += report_text::ROW_PITCH;
    ui::text(
        pages,
        tab,
        text,
        bounds,
        false,
        palette[if heading { 16 } else { 0 }],
    )
}

fn linked_record(building: &openmt2001::render_scene::InspectionBuilding) -> Option<&[u8; 0x220]> {
    building
        .business()
        .map(|b| &b.record)
        .or_else(|| building.initialized_apartment.as_ref().map(|b| &b.record))
}
fn linked_business(building: &openmt2001::render_scene::InspectionBuilding) -> bool {
    linked_record(building).is_some()
}

// 4b7950 resolves apartments as well as retail/landscape businesses. Match
// every building by business+4, offered commodity, or selected business+210.
fn locate_footprint_color(
    building: &openmt2001::render_scene::InspectionBuilding,
    catalog: Option<&BusinessCatalog>,
    base: u32,
    commodity: bool,
    selected: Option<u32>,
    owned: Option<u32>,
    tick: u32,
) -> u32 {
    let record = linked_record(building);
    let Some(record) = record else {
        // 4b7a8d: scenery without a business link retains the white fallback.
        return 0xffffffff;
    };
    let kind = u32::from_le_bytes(record[4..8].try_into().unwrap());
    if let Some(owned) = owned {
        return if u32::from_le_bytes(record[0x210..0x214].try_into().unwrap()) == owned
            && flash_white(tick)
        {
            0xffffffff
        } else {
            base
        };
    }
    if commodity {
        let mask = catalog
            .and_then(|c| c.rows().get(kind as usize))
            .map(|r| u32::from_le_bytes(r[0x70..0x74].try_into().unwrap()))
            .unwrap_or(0);
        commodity_color(base, mask, selected, tick)
    } else {
        type_color(base, kind, selected, tick)
    }
}
/// 0x42b180 stores tick*10 and shifts it into the top byte, so only the low
/// byte survives: a rising ramp that wraps every 25.6 ticks.
fn poll_marker_alpha(tick: u32) -> u32 {
    tick.wrapping_mul(10) & 255
}
// 4b77b5..4b77ce: white for 17..31, owner colour for 0..16.
fn flash_white(tick: u32) -> bool {
    tick & 31 > 16
}

/// 403660/402f50 style the secondary column through 431b40; business
/// labels stay palette0 (431ba0). 4419f0 samples the UI counter 822d40.
fn business_row_palette(row: &crate::block_information::business::Row, tick: u32) -> [usize; 2] {
    use crate::block_information::business::{Row, Value};
    match row {
        Row::Heading(_) => [16, 9],
        Row::Total { amount, .. } => [0, if *amount < 0. { 10 } else { 9 }],
        Row::Business {
            value,
            accent,
            negative,
            ..
        } => {
            // N/A and takeover values keep finish_line's palette9 and
            // never receive the numeric Profit/Efficiency blink flag.
            let numeric = matches!(value, Value::Integer(_) | Value::Ratio(..));
            let loss = numeric && *negative;
            let alternate = numeric && *accent && flash_white(tick);
            [
                0,
                match (loss, alternate) {
                    (false, false) => 9,
                    (false, true) => 3,
                    (true, false) => 10,
                    (true, true) => 2,
                },
            ]
        }
        _ => [0, 9],
    }
}

fn commodity_color(base: u32, mask: u32, selected: Option<u32>, tick: u32) -> u32 {
    if selected.is_some_and(|id| id < 32 && mask & (1 << id) != 0) && flash_white(tick) {
        0xffffffff
    } else {
        base
    }
}
fn owner_color(palette: &[u32; 10], character: Option<u32>) -> Result<u32, String> {
    character.map_or(Ok(0xff808080), |c| {
        palette
            .get(c as usize)
            .copied()
            .ok_or("owner character leaves palette".into())
    })
}
fn type_color(base: u32, kind: u32, selected: Option<u32>, tick: u32) -> u32 {
    if Some(kind) == selected && flash_white(tick) {
        0xffffffff
    } else {
        base
    }
}
// City Information enables the mode-3 footprints at 0x410605. Its refreshed
// building colours (0x42a600) retain the owner palette or unowned grey, including
// apartments and city buildings, without Locator's selection highlighting.
fn city_information_footprints(
    palette: &[u32; 10],
    buildings: &[InspectionBuilding],
    colors: Option<&[u32; 600]>,
) -> Result<Surface, String> {
    let mut surface = Surface::solid();
    for building in buildings {
        // 4b7a8d: every page paints a building with no linked business white.
        if !linked_business(building) {
            append_footprint(&mut surface, building, 0xffffffff);
            continue;
        }
        let color = if let Some(colors) = colors {
            let slot = building
                .runtime_slot
                .or(building.saved_slot)
                .ok_or("City Information footprint has no building slot")?;
            *colors
                .get(slot)
                .ok_or("City Information footprint slot leaves building arena")?
        } else {
            owner_color(palette, building.saved_owner_character)?
        };
        append_footprint(&mut surface, building, color);
    }
    Ok(surface)
}

fn append_footprint(surface: &mut Surface, building: &InspectionBuilding, color: u32) {
    let bounds = building
        .bounds
        .map(|p| std::array::from_fn(|i| p[i] + building.translation[i]));
    let points = footprint(bounds);
    for i in [0, 1, 2, 0, 2, 3] {
        let p = points[i];
        surface.vertices.push([
            p[0],
            p[1],
            p[2],
            ((color >> 16) & 255) as f32 / 255.,
            ((color >> 8) & 255) as f32 / 255.,
            (color & 255) as f32 / 255.,
            0.,
            0.,
        ]);
        surface.alpha.push((color >> 24) as u8);
    }
}

fn footprint(bounds: [[f32; 3]; 8]) -> [[f32; 3]; 4] {
    [(0, 2., 2.), (1, -2., 2.), (7, -2., -2.), (6, 2., -2.)].map(|(i, x, z)| {
        [
            (f64::from(bounds[i][0]) + x) as f32,
            0.,
            (f64::from(bounds[i][2]) + z) as f32,
        ]
    })
}
fn inside(p: [f32; 2], b: [f32; 4]) -> bool {
    p[0] >= b[0] && p[0] < b[2] && p[1] >= b[1] && p[1] < b[3]
}
fn validate_order(order: &[u32; 45]) -> Result<(), String> {
    let mut seen = [false; 45];
    for &i in order {
        let v = seen
            .get_mut(i as usize)
            .ok_or("Locator order leaves catalog")?;
        if *v {
            return Err("duplicate Locator order".into());
        }
        *v = true;
    }
    Ok(())
}
fn rows(catalog: &BusinessCatalog, order: &[u32; 45]) -> Result<Vec<Row>, String> {
    validate_order(order)?;
    let entry = |i: usize| {
        let r = &catalog.rows()[i];
        Row {
            label: u32::from_le_bytes(r[4..8].try_into().unwrap()),
            kind: u32::from_le_bytes(r[..4].try_into().unwrap()),
        }
    };
    let mut out = vec![
        Row {
            label: 1140,
            kind: u32::MAX,
        },
        entry(42),
        entry(43),
    ];
    for (hour, title) in [(9, 1526), (18, 1527)] {
        out.push(Row {
            label: u32::MAX,
            kind: u32::MAX,
        });
        out.push(Row {
            label: title,
            kind: u32::MAX,
        });
        for &i in order {
            let r = &catalog.rows()[i as usize];
            if r[0x30] == 1 && r[0x5c] == hour {
                out.push(entry(i as usize));
            }
        }
    }
    Ok(out)
}
pub fn paint_rights_caption(
    pages: &mut [Surface],
    tab: &[u8],
    value: &[u8],
    bounds: [f32; 4],
    color: u32,
) -> Result<(), String> {
    let font = openmt2001::font::Font::parse(tab)?;
    let value = value.strip_suffix(&[0]).unwrap_or(value);
    let (offsets, text) =
        openmt2001::prompt_queue::wrap_with_gap(tab, value, (bounds[2] - bounds[0]) as i32, -1)?;
    // Native441220/4419f0: font0, scale1, gap-1, centered two rows;
    // 88x25 yields x offsets7/31, y4 then12 and line height8.
    for (line, range) in offsets.windows(2).enumerate() {
        let value = &text[range[0]..range[1].min(text.len())];
        let value = value.strip_suffix(&[0]).unwrap_or(value);
        let width = ui::text_width(tab, value, 1.)? as f32;
        for glyph in font.layout(
            value,
            openmt2001::font::Layout {
                //440736 adds0.5 beforeFTOL; the parent left is truncated
                //separately at44077b. A half-pixel center must round up here.
                origin: [
                    bounds[0].trunc() + ((bounds[2] - bounds[0] - width) * 0.5 + 0.5).trunc(),
                    bounds[1] + 4. + line as f32 * 8.,
                ],
                depth: 0.5,
                scale: 1.,
                gap: -1,
                baseline: 0,
            },
        )? {
            // Native4e7730 submits the internal space's degenerate quad too;
            // this caption has no per-glyph host clipping/scaling phase.
            pages[glyph.page].quad(glyph.positions.map(|p| [p[0], p[1]]), glyph.uv, [color; 4]);
        }
    }
    Ok(())
}

//430d8f..430e53 submits selected rows before4419f0, using the full list widget.
fn type_selection_bounds([l, t, r, _]: [f32; 4], row: usize, pitch: f32) -> [f32; 4] {
    [
        l + 1.,
        t + row as f32 * pitch + 4.,
        r - 1.,
        t + row as f32 * pitch + (pitch + 3.),
    ]
}
/// Original40e328/43ac10 and40e448; scroll width comes from texture105.
fn type_list_layout([l, t, r, b]: [f32; 4], scroll_width: f32) -> ([f32; 4], [f32; 4]) {
    use openmt2001::x87::Sum;
    let mut width = Sum::from_f32(r).unwrap();
    width.add_f32(-l).unwrap();
    width.add_f32(-scroll_width).unwrap();
    width.add_f32(-4.).unwrap();
    let mut top = Sum::from_f32(t).unwrap();
    top.add_f32(40.).unwrap();
    let top = top.to_f32();
    let mut height = Sum::from_f32(b).unwrap();
    height.add_f32(-70.).unwrap();
    let height = height.to_f32();
    let mut right = Sum::from_f32(l).unwrap();
    right.add_f32(width.to_f32()).unwrap();
    let mut bottom = Sum::from_f32(top).unwrap();
    bottom.add_f32(height).unwrap();
    let mut y = Sum::from_f32(t).unwrap();
    y.add_f32(42.).unwrap();
    let mut length = Sum::from_f32(b).unwrap();
    length.add(y.negated());
    let length = length.ftol_low_word();
    let y = y.ftol_low_word();
    let mut x = Sum::from_f32(r).unwrap();
    x.add_f32(-scroll_width).unwrap();
    let x = x.ftol_low_word();
    (
        [l, top, right.to_f32(), bottom.to_f32()],
        [x as f32, y as f32, (x + 16) as f32, (y + length) as f32],
    )
}

#[cfg(test)]
#[path = "locator/list_input_tests.rs"]
mod list_input_tests;

#[cfg(test)]
mod tests {
    #[test]
    fn block_report_columns_and_accent_phases_match_original() {
        use crate::block_information::business::{Row, Value};
        let tab = ui::synthetic_text_font(7, 9);
        let layout = report_text::Layout {
            bounds: [30., 70., 174., 290.],
        };
        let mut palette = [0xffffffff; 18];
        for (index, color) in [
            (2, 0xffff0000),
            (3, 0xff288be1),
            (9, 0xff6ed1e1),
            (10, 0xffe56464),
            (16, 0xff3afd87),
        ] {
            palette[index] = color;
        }
        for (value, negative) in [
            (Value::Integer(100), false),
            (Value::Integer(0), false),
            (Value::Integer(-100), true),
            (Value::Ratio(5, 10), false),
        ] {
            for accent in [false, true] {
                let row = Row::Business {
                    slot: 42,
                    label: 1,
                    value: value.clone(),
                    accent,
                    negative,
                };
                // The phase is asymmetric: ticks 0..=16 use the first
                // palette, 17..=31 the second, then wrap to the first.
                for (tick, second) in [(0, false), (16, false), (17, true), (31, true), (32, false)]
                {
                    let expected = match (negative, accent && second) {
                        (false, false) => 0xff6ed1e1,
                        (false, true) => 0xff288be1,
                        (true, false) => 0xffe56464,
                        (true, true) => 0xffff0000,
                    };
                    let colors = business_row_palette(&row, tick).map(|index| palette[index]);
                    assert_eq!(colors, [0xffffffff, expected], "{row:?} tick{tick}");
                    let mut pages = [Surface::solid(), Surface::solid()];
                    report_text::paint_linked_pair(
                        &mut pages,
                        &tab,
                        &layout,
                        0,
                        [&[33], &[34]],
                        colors,
                    )
                    .unwrap();
                    assert_eq!(pages[0].vertices.len(), 12);
                    for (glyph, color) in pages[0].vertices.as_chunks::<6>().0.iter().zip(colors) {
                        let rgb = [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.);
                        assert!(glyph.iter().all(|vertex| vertex[3..6] == rgb));
                    }
                }
            }
        }
        // These paths never install the numeric completion flag.
        for value in [Value::Label(1392), Value::Money(100.)] {
            let row = Row::Business {
                slot: 42,
                label: 1,
                value,
                accent: true,
                negative: false,
            };
            assert_eq!(business_row_palette(&row, 16), [0, 9]);
            assert_eq!(business_row_palette(&row, 17), [0, 9]);
        }
    }

    #[test]
    fn block_profit_subtotals_keep_white_labels_and_do_not_blink() {
        use crate::block_information::business::Row;
        for owner in [0, 1, 6] {
            for (amount, color) in [(-100., 10), (0., 9), (100., 9)] {
                for tick in [0, 16, 17, 31, 32, u32::MAX] {
                    assert_eq!(
                        business_row_palette(&Row::Total { owner, amount }, tick),
                        [0, color]
                    );
                    assert_eq!(business_row_palette(&Row::Heading(owner), tick), [16, 9]);
                }
            }
        }
    }

    #[test]
    fn property_title_hit_uses_unshifted_two_line_child_rectangle() {
        let bounds = property_title_action_bounds([30., 5., 180., 15.], [40., 15., 190., 29.]);
        assert_eq!(bounds, [30., 5., 180., 29.]);
        for point in [[31., 5.], [179., 29.], [100., 10.], [100., 24.]] {
            assert_eq!(
                property_title_control(bounds, point),
                Some(crate::utility_report::PROPERTY_TITLE_CONTROL)
            );
        }
        // Decorative backing/icon and caption inset do not shift the child.
        for point in [[30., 10.], [180., 10.], [100., 4.], [100., 30.]] {
            assert_eq!(property_title_control(bounds, point), None);
        }
    }
    #[test]
    fn locator_list_retains_full_size_rows_green_heading_and_full_height_track() {
        let tab = ui::synthetic_text_font(7, 9);
        let mut pages = [Surface::solid(), Surface::solid()];
        let mut solid = Surface::solid();
        let layout = report_text::Layout {
            bounds: [30., 70., 174., 290.],
        };
        let mut palette = [0xffffffff; 18];
        palette[16] = 0xffaabbcc;
        palette[17] = 0xff01762f;
        for (row, heading) in [(0, true), (1, false)] {
            paint_locate_row(
                &mut pages,
                &tab,
                &mut solid,
                &layout,
                row,
                &[33],
                heading,
                false,
                &palette,
            )
            .unwrap();
        }
        let check_rect = |surface: &Surface, [l, t, r, b]: [f32; 4], color: u32| {
            for (vertex, point) in
                surface.vertices[..6]
                    .iter()
                    .zip([[l, t], [l, b], [r, b], [l, t], [r, b], [r, t]])
            {
                assert_eq!(vertex[..2], point);
                assert_eq!(
                    vertex[3..6],
                    [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.)
                );
            }
        };
        check_rect(&solid, [31., 73., 173., 83.], palette[17]);
        assert_eq!(solid.vertices.len(), 6);
        let rows = &pages[0].vertices;
        assert_eq!(rows.len(), 12);
        assert_eq!(rows[6][1] - rows[0][1], 11.);
        for (row, color) in [(0, palette[16]), (1, palette[0])] {
            let glyph = &rows[row * 6..row * 6 + 6];
            assert_eq!(glyph[0][1] - glyph[2][1], 9.);
            assert_eq!(glyph[1][0] - glyph[0][0], 7.);
            assert_eq!(
                glyph[0][3..6],
                [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.)
            );
        }

        let arrows = std::array::from_fn(|_| std::array::from_fn(|_| Surface::solid()));
        let list = navigator_report::List {
            pages: &pages,
            tab: &tab,
            strings: &[],
            palette: &palette,
            arrows: &arrows,
        };
        let layout = navigator_report::Layout {
            list: layout,
            scrollbar: [178., 72., 194., 295.],
        };
        let surfaces = list.paint_scrollbar(Surface::solid(), &layout, 50, 0, None, None);
        check_rect(&surfaces[0], [180., 83., 193., 284.], 0xcc183088);
    }

    pub(super) fn map_building(
        lot: [u8; 4],
        owner: Option<u32>,
        slot: usize,
    ) -> InspectionBuilding {
        let [x, z, width, depth] = lot.map(f32::from);
        // Synthetic model bounds for 10-unit lot cells on a block at (100, 200).
        let bounds = std::array::from_fn(|corner| {
            [
                if corner & 1 == 0 {
                    -width * 5.
                } else {
                    width * 5.
                },
                if corner & 2 == 0 { 0. } else { 20. },
                if corner & 4 == 0 {
                    -depth * 5.
                } else {
                    depth * 5.
                },
            ]
        });
        InspectionBuilding {
            category: 0,
            category_position: 0,
            saved_slot: None,
            runtime_slot: Some(slot),
            lot,
            height: 2,
            kind: 0,
            quality: 0,
            saved_business: None,
            initialized_business: owner.map(|character| {
                openmt2001::render_scene::SavedBusinessInspection {
                    slot,
                    record: [0; 0x220],
                    owner_character: Some(character),
                    business_type: 0,
                    name_text_id: 0,
                    account: openmt2001::economy::BusinessAccount {
                        cost_balance: 0.,
                        balance: 0.,
                    },
                }
            }),
            initialized_apartment: None,
            saved_owner_character: owner,
            camera_entrance: None,
            bounds,
            center: [0.; 3],
            radius: 0.,
            translation: [65. + x * 10. + width * 5., 0.5, 165. + z * 10. + depth * 5.],
        }
    }

    fn assert_map_rect(surface: &Surface, index: usize, rect: [f32; 4], color: u32) {
        let [left, top, right, bottom] = rect;
        let corners = [[left, top], [right, top], [right, bottom], [left, bottom]];
        for (vertex, corner) in surface.vertices[index * 6..index * 6 + 6]
            .iter()
            .zip([0, 1, 2, 0, 2, 3])
        {
            assert_eq!(&vertex[..3], &[corners[corner][0], 0., corners[corner][1]]);
            assert_eq!(
                &vertex[3..6],
                &[16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.)
            );
        }
        assert_eq!(
            &surface.alpha[index * 6..index * 6 + 6],
            &[(color >> 24) as u8; 6]
        );
    }

    #[test]
    fn city_information_footprints_follow_live_lots_and_owner_colors() {
        let mut palette = [0; 10];
        palette[0] = 0xffff0000;
        palette[2] = 0xff00ff00;
        palette[6] = 0xffffc0cb;
        let mut buildings = vec![
            map_building([0, 0, 2, 3], Some(0), 17),
            map_building([3, 0, 1, 2], Some(2), 4),
            map_building([4, 4, 3, 3], None, 99),
            map_building([0, 5, 2, 2], Some(6), 5),
        ];
        buildings[2].kind = 2;
        // Apartments retain their owner's colour even without a retail record.
        buildings[3].kind = 1;
        buildings[3].initialized_business = None;
        for building in [2, 3] {
            buildings[building].initialized_apartment =
                Some(openmt2001::render_scene::InitializedApartmentInspection {
                    slot: building,
                    name_text_id: 0,
                    record: [0; 0x220],
                    owner_character: buildings[building].saved_owner_character,
                });
        }
        let surface = city_information_footprints(&palette, &buildings, None).unwrap();
        assert_eq!(surface.vertices.len(), 24);
        assert_map_rect(&surface, 0, [67., 167., 83., 193.], palette[0]);
        assert_map_rect(&surface, 1, [97., 167., 103., 183.], palette[2]);
        assert_map_rect(&surface, 2, [107., 207., 133., 233.], 0xff808080);
        assert_map_rect(&surface, 3, [67., 217., 83., 233.], palette[6]);

        // Rebuilding the layer consumes the current records after demolition
        // and ownership changes, with no retained stale rectangles.
        buildings.remove(0);
        buildings[0].saved_owner_character = Some(0);
        let surface = city_information_footprints(&palette, &buildings, None).unwrap();
        assert_eq!(surface.vertices.len(), 18);
        assert_map_rect(&surface, 0, [97., 167., 103., 183.], palette[0]);

        // 4b7a8d: a building with no linked business is white on every page,
        // whatever its owner or live colour, with or without the live colours.
        let mut scenery = map_building([8, 0, 1, 1], Some(2), 7);
        scenery.initialized_business = None;
        buildings.push(scenery);
        let surface = city_information_footprints(&palette, &buildings, None).unwrap();
        assert_eq!(surface.vertices.len(), 24);
        assert_map_rect(&surface, 3, [147., 167., 153., 173.], 0xffffffff);
        let mut live = [0xff123456; 600];
        live[7] = 0xff654321;
        let surface = city_information_footprints(&palette, &buildings, Some(&live)).unwrap();
        assert_map_rect(&surface, 3, [147., 167., 153., 173.], 0xffffffff);
        buildings.pop();

        // The live graph's colours use pool slots, not the scene's draw order.
        let mut colors = [0; 600];
        colors[4] = 0xff123456;
        colors[99] = 0xff808080;
        colors[5] = palette[6];
        buildings[0].saved_slot = Some(1);
        buildings[2].saved_slot = buildings[2].runtime_slot.take();
        let surface = city_information_footprints(&palette, &buildings, Some(&colors)).unwrap();
        assert_map_rect(&surface, 0, [97., 167., 103., 183.], colors[4]);
        assert_map_rect(&surface, 1, [107., 207., 133., 233.], colors[99]);
        assert_map_rect(&surface, 2, [67., 217., 83., 233.], colors[5]);
    }

    #[test]
    #[ignore = "requires original Locator list and vertical scrollbar fixture"]
    fn matches_native_locator_list_and_scrollbar() {
        let bytes = std::fs::read(openmt2001::fixtures::path("NATIVE_LOCATOR_LIST")).unwrap();
        assert_eq!(&bytes[..8], b"MTLOCL01");
        let mut at = 8;
        let word = |at: &mut usize| {
            let value = u32::from_le_bytes(bytes[*at..*at + 4].try_into().unwrap());
            *at += 4;
            value
        };
        assert_eq!(word(&mut at), 0x037f);
        let count = word(&mut at);
        let mut native_track = [0.; 4];
        for _ in 0..count {
            let data: [f32; 21] = std::array::from_fn(|_| f32::from_bits(word(&mut at)));
            let (list, scroll) = super::type_list_layout(data[..4].try_into().unwrap(), data[4]);
            let track = crate::ui::slider_track(scroll, true);
            native_track = track;
            let arrows = crate::ui::slider_arrows(scroll, true);
            let actual = list
                .into_iter()
                .chain(track)
                .chain(arrows.into_iter().flatten())
                .map(f32::to_bits)
                .collect::<Vec<_>>();
            assert_eq!(
                actual,
                data[5..].iter().map(|v| v.to_bits()).collect::<Vec<_>>()
            );
        }
        for _ in 0..word(&mut at) {
            let maximum = word(&mut at) as i32;
            let value = word(&mut at) as i32;
            let disabled = word(&mut at) != 0;
            let handle = crate::ui::slider_handle(native_track, value, maximum, true);
            for value in handle {
                assert_eq!(value.to_bits(), word(&mut at));
            }
            let enabled = maximum > 0 && !disabled;
            for _ in 0..4 {
                assert_eq!(word(&mut at), if enabled { 0xff1067cf } else { 0xcc676767 });
            }
            let colors = if enabled {
                [0xff90c0e0, 0xff104790]
            } else {
                [0xb4505050, 0xb4909090]
            };
            for (edge, color) in crate::ui::slider_edges(handle).into_iter().zip(colors) {
                for [x, y] in edge {
                    assert_eq!(x.to_bits(), word(&mut at));
                    assert_eq!(y.to_bits(), word(&mut at));
                    assert_eq!(0.5f32.to_bits(), word(&mut at));
                    assert_eq!(color, word(&mut at));
                }
            }
        }
        for _ in 0..word(&mut at) {
            let maximum = word(&mut at) as i32;
            let point = word(&mut at) as f32;
            let value = word(&mut at) as i32;
            assert_eq!(
                crate::ui::slider_selection(native_track, point, maximum, true),
                value
            );
        }
        for _ in 0..word(&mut at) {
            let side = word(&mut at) as usize;
            for (pressed, hovered, enabled) in [
                (false, false, true),
                (false, true, true),
                (true, true, true),
                (false, false, false),
                (true, false, true),
            ] {
                assert_eq!(
                    crate::ui::slider_arrow_texture(side, pressed, hovered, enabled, true) as u32,
                    word(&mut at)
                );
            }
        }
        assert_eq!(at, bytes.len());
        let native = std::fs::read(
            std::path::Path::new(&openmt2001::fixtures::path("NATIVE_LOCATOR_LIST"))
                .with_file_name("native-locator-selection.bin"),
        )
        .unwrap();
        assert_eq!(&native[..8], b"MTLOCSEL");
        let mut at = 8;
        let word = |at: &mut usize| {
            let value = u32::from_le_bytes(native[*at..*at + 4].try_into().unwrap());
            *at += 4;
            value
        };
        assert_eq!(word(&mut at), 0x037f);
        let list: [f32; 4] = std::array::from_fn(|_| f32::from_bits(word(&mut at)));
        for _ in 0..word(&mut at) {
            let selection = word(&mut at) as i32;
            let count = word(&mut at);
            if selection < 0 {
                assert_eq!(count, 0);
                continue;
            }
            assert_eq!(count, 1);
            // This painter oracle explicitly supplies a ten-unit row advance;
            // installed font3 lists instead use report_text::ROW_PITCH.
            for value in super::type_selection_bounds(list, selection as usize, 10.) {
                assert_eq!(value.to_bits(), word(&mut at));
            }
            assert_eq!(word(&mut at), 0.5f32.to_bits());
            assert_eq!(word(&mut at), 0xff288be1);
        }
        assert_eq!(at, native.len());
    }

    use super::*;
    #[test]
    #[ignore = "requires original commodity Locator oracle"]
    fn matches_native_locator_commodities() {
        let bytes = fs::read(openmt2001::fixtures::path("NATIVE_LOCATOR_COMMODITIES")).unwrap();
        assert_eq!(&bytes[..8], b"MTLCM001");
        let mut at = 8;
        let rows = std::array::from_fn(|_| {
            let row = bytes[at..at + 28].try_into().unwrap();
            at += 28;
            row
        });
        let mut word = || {
            let v = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            at += 4;
            v
        };
        let order = std::array::from_fn(|_| word());
        let memberships = std::array::from_fn(|_| word());
        let count = word();
        let expected = (0..count)
            .map(|_| Row {
                label: word(),
                kind: word(),
            })
            .collect::<Vec<_>>();
        assert_eq!(
            commodity_rows(&rows, &order, memberships).unwrap(),
            expected
        );
        let count = word();
        for _ in 0..count {
            let mask = word();
            let offers = word();
            let id = word();
            let blink = word();
            let color = word();
            assert_eq!(mask.count_ones(), offers);
            assert_eq!(
                commodity_color(0xff123456, mask, Some(id), if blink != 0 { 17 } else { 0 }),
                color
            );
        }
        assert_eq!(at, bytes.len());
    }
    #[test]
    #[ignore = "requires original Locator owner and ground quad oracle"]
    fn matches_native_locator_overlay() {
        let bytes = fs::read(openmt2001::fixtures::path("NATIVE_LOCATOR_OVERLAY")).unwrap();
        assert_eq!(&bytes[..8], b"MTLOV001");
        let mut at = 8;
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let palette = std::array::from_fn(|_| {
            let v = word(at);
            at += 4;
            v
        });
        let count = word(at);
        at += 4;
        for _ in 0..count {
            let character = word(at);
            let expected = word(at + 4);
            at += 8;
            assert_eq!(
                owner_color(&palette, (character != u32::MAX).then_some(character)).unwrap(),
                expected
            );
        }
        let count = word(at);
        at += 4;
        for _ in 0..count {
            let bounds = std::array::from_fn(|_| {
                std::array::from_fn(|_| {
                    let f = f32::from_bits(word(at));
                    at += 4;
                    f
                })
            });
            let expected = &bytes[at..at + 48];
            at += 48;
            assert_eq!(
                footprint(bounds)
                    .into_iter()
                    .flatten()
                    .flat_map(f32::to_le_bytes)
                    .collect::<Vec<_>>(),
                expected
            );
        }
        assert_eq!(at, bytes.len());
        assert!(owner_color(&palette, Some(10)).is_err());
    }
    #[test]
    #[ignore = "requires original save, scene, font and language assets"]
    fn locator_saved_inspection_flow() {
        use openmt2001::render_scene::{OriginalAssets, Request, Source, assemble};
        let read = |name| fs::read(openmt2001::fixtures::path(name)).unwrap();
        let exe = read("OPENMT2001_EXE");
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let build = read("OPENMT2001_BUILD_FILE");
        let exe_path = openmt2001::fixtures::path("EXE");
        let language = exe_path
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("US/language/usa");
        let off = fs::read(language.join("tycoon.off")).unwrap();
        let bin = fs::read(language.join("tycoon.bin")).unwrap();
        let mut offset = 0;
        let strings = off
            .as_chunks::<2>()
            .0
            .iter()
            .map(|n| {
                let len = u16::from_le_bytes(*n) as usize;
                let text = &bin[offset..offset + len];
                offset += len;
                text
            })
            .collect::<Vec<_>>();
        let sun = openmt2001::fixtures::path("SUNCOLS");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let assets = Assets::load(
            &index,
            &archive,
            sun.parent().unwrap().parent().unwrap(),
            &strings,
            &exe,
        )
        .unwrap();
        let mouse_center = |b: [f32; 4]| [(b[0] + b[2]) as i32, (b[1] + b[3]) as i32];
        let city_points = assets.city_layout.buttons.map(mouse_center);
        let people_points =
            [false, true].map(|right| mouse_center(assets.people_arrow_bounds(right)));
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(target_os = "windows") {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let adjustment = crate::business_adjustment::Assets::load(
            &index,
            &archive,
            sun.parent().unwrap().parent().unwrap(),
            &strings,
            &exe,
        )
        .unwrap();
        let prompts = crate::prompt::Assets::load(
            &index,
            &archive,
            sun.parent().unwrap().parent().unwrap(),
            &strings,
            &openmt2001::pe::PeImage::parse(&exe).unwrap(),
        )
        .unwrap();
        for name in ["OPENMT2001_SAVE_ONE", "OPENMT2001_SAVE_TWO"] {
            let save = read(name);
            let mut scene = assemble(Request {
                build_file: &build,
                source: Source::Save(&save),
                original: Some(OriginalAssets {
                    executable: &exe,
                    directory: &directory,
                    archive: &archive,
                }),
                suncols: None,
                phase: None,
                camera: Some(
                    crate::navigation::Navigation::load(&index, &archive, &exe)
                        .unwrap()
                        .camera,
                ),
                width: crate::frame_target::LOGICAL_SIZE[0],
                height: crate::frame_target::LOGICAL_SIZE[1],
                animated: false,
            })
            .unwrap();
            let original = openmt2001::save::SaveFile::parse(&save).unwrap();
            let report = crate::block_information::Report::from_save(
                &original,
                &PeImage::parse(&exe).unwrap(),
            )
            .unwrap()
            .unwrap();
            let board = openmt2001::board::Board::from_v14(&PeImage::parse(&exe).unwrap()).unwrap();
            for block in &board.blocks {
                if !report.available(block.id) {
                    continue;
                }
                let mut title = crate::utility_report::View::default();
                title.select(Some(block.id));
                let [l, t, r, b] = assets.property_title_action_bounds;
                assets.property_pointer(
                    &mut title,
                    Some([(l + r) as i32, (t + b) as i32]),
                    &report,
                    block.id,
                );
                assert!(title.mouse(true));
                assert!(title.mouse(false));
                assert_eq!(title.take_property_reselect(), Some(block.id));
                assert_eq!(title.take_tutorial_control(), None);
                let (_panel, bounds) = assets.block_panel(&renderer, &report, block.id).unwrap();
                assert!(bounds[2] < 200.);
                if report.categories[block.id].is_some() {
                    let mut view = crate::utility_report::View::default();
                    view.select(Some(block.id));
                    let [l, t, r, b] = assets.city_layout.buttons[1];
                    assets.utility_pointer(&mut view, Some([(l + r) as i32, (t + b) as i32]));
                    assert!(view.mouse(true));
                    assert!(view.mouse(false));
                    assert!(view.details);
                    let (_land, _) = assets
                        .property_panel(&renderer, &report, block.id, &view)
                        .unwrap();
                    for (row_index, row) in report.land_rent[block.id].iter().enumerate() {
                        if let crate::block_information::land_rent::Row::Business(b) = row {
                            view.scroll =
                                row_index.saturating_sub(assets.land_rent_visible_rows() - 1);
                            let y = (assets.bounds[1]
                                + 43.
                                + ((row_index - view.scroll) as f32 + 0.5)
                                    * report_text::ROW_PITCH)
                                * 2.;
                            assets.utility_pointer(&mut view, None);
                            assets.land_rent_pointer(
                                &mut view,
                                Some([100, y as i32]),
                                &report,
                                block.id,
                            );
                            assert_eq!(view.row_hover, Some(b.slot));
                            assert!(view.mouse(true));
                            assert!(view.mouse(false));
                            assert_eq!(view.requested_slot.take(), Some(b.slot));
                            assert!(
                                scene
                                    .inspection_buildings
                                    .iter()
                                    .any(|building| building.category == block.id
                                        && building.saved_slot == Some(b.slot))
                            );
                        }
                    }
                    #[cfg(feature = "capture")]
                    if block.name.to_lowercase().contains("james")
                        && let Ok(prefix) = std::env::var("OPENMT2001_LAND_RENT_CAPTURE")
                    {
                        capture(
                            &renderer,
                            &_land,
                            &scene,
                            &format!(
                                "{prefix}-{}.png",
                                if name == "OPENMT2001_SAVE_ONE" {
                                    "one"
                                } else {
                                    "two"
                                }
                            ),
                        );
                    }
                }

                if let Some(utility) = report
                    .utility_categories
                    .iter()
                    .position(|&id| id == block.id)
                {
                    let mut view = crate::utility_report::View::default();
                    view.select(Some(block.id));
                    let [l, t, r, b] = assets.city_layout.buttons[1];
                    assets.utility_pointer(&mut view, Some([(l + r) as i32, (t + b) as i32]));
                    assert!(view.mouse(true));
                    assert!(view.mouse(false));
                    assert!(view.details);
                    assert_eq!(view.title(Some(utility)), 1806 + utility);
                    let (bills, _) = assets
                        .property_panel(&renderer, &report, block.id, &view)
                        .unwrap();
                    #[cfg(feature = "capture")]
                    if let Ok(prefix) = std::env::var("OPENMT2001_UTILITY_REPORT_CAPTURE") {
                        capture(
                            &renderer,
                            &bills,
                            &scene,
                            &format!(
                                "{prefix}-{}-{}-bills.png",
                                if name == "OPENMT2001_SAVE_ONE" {
                                    "one"
                                } else {
                                    "two"
                                },
                                block.id
                            ),
                        );
                    }
                    let [l, t, r, b] = assets.city_layout.buttons[0];
                    assets.utility_pointer(&mut view, Some([(l + r) as i32, (t + b) as i32]));
                    assert!(view.mouse(true));
                    assert!(view.mouse(false));
                    assert!(!view.details);
                    drop(bills);
                }
                #[cfg(feature = "capture")]
                if report.utility_categories.contains(&block.id)
                    && let Ok(prefix) = std::env::var("OPENMT2001_UTILITY_REPORT_CAPTURE")
                {
                    capture(
                        &renderer,
                        &_panel,
                        &scene,
                        &format!(
                            "{prefix}-{}-{}.png",
                            if name == "OPENMT2001_SAVE_ONE" {
                                "one"
                            } else {
                                "two"
                            },
                            block.id
                        ),
                    );
                }

                #[cfg(feature = "capture")]
                if block.name.to_lowercase().contains("pacific")
                    && let Ok(prefix) = std::env::var("OPENMT2001_BLOCK_INFORMATION_CAPTURE")
                {
                    // This is the settled original mode12 property pose, distinct
                    // from the strategic planning camera used by the report suite.
                    let property_id = board
                        .blocks
                        .iter()
                        .find(|b| b.name.to_lowercase().contains("james"))
                        .unwrap()
                        .id;
                    let (property_panel, _) =
                        assets.block_panel(&renderer, &report, property_id).unwrap();
                    let center = assets.category_centers[property_id];
                    let mut controls = openmt2001::camera::BlockCamera {
                        center: [center[0], 0., center[1]],
                        angle: -std::f32::consts::FRAC_PI_2,
                        height: openmt2001::gameplay_values::camera::BLOCK_CAMERA_HEIGHT,
                        radius: openmt2001::gameplay_values::camera::BLOCK_CAMERA_RADIUS,
                    };
                    let (eye, target) = controls.tick([false; 4]);
                    let property = assemble(Request {
                        build_file: &build,
                        source: Source::Save(&save),
                        original: Some(OriginalAssets {
                            executable: &exe,
                            directory: &directory,
                            archive: &archive,
                        }),
                        suncols: None,
                        phase: None,
                        camera: Some(openmt2001::flyby::CameraSample {
                            eye,
                            target,
                            up: [0., 1., 0.],
                            vertical_fov: 45.,
                        }),
                        width: crate::frame_target::LOGICAL_SIZE[0],
                        height: crate::frame_target::LOGICAL_SIZE[1],
                        animated: false,
                    })
                    .unwrap();
                    capture(
                        &renderer,
                        &property_panel,
                        &property,
                        &format!(
                            "{prefix}-property-{}.png",
                            if name == "OPENMT2001_SAVE_ONE" {
                                "one"
                            } else {
                                "two"
                            }
                        ),
                    );
                    capture(
                        &renderer,
                        &_panel,
                        &scene,
                        &format!(
                            "{prefix}-{}.png",
                            if name == "OPENMT2001_SAVE_ONE" {
                                "one"
                            } else {
                                "two"
                            }
                        ),
                    );
                    if name == "OPENMT2001_SAVE_ONE" {
                        let mut diagnostic = report.clone();
                        diagnostic.categories[block.id] = Some(
                            crate::block_information::rows(2.995, 0.005, 1, 1, 1, 120).unwrap(),
                        );
                        let (panel, _) = assets
                            .block_panel(&renderer, &diagnostic, block.id)
                            .unwrap();
                        capture(
                            &renderer,
                            &panel,
                            &scene,
                            &format!("{prefix}-diagnostic.png"),
                        );
                    }
                }
            }
            let economy = original.economy().unwrap();
            let businesses = economy.businesses().collect::<Vec<_>>();
            let saved_buildings = original.buildings().unwrap();
            let players = original.players().unwrap();
            for building in &scene.inspection_buildings {
                let owner = saved_buildings
                    .iter()
                    .find(|b| Some(b.slot) == building.saved_slot)
                    .unwrap()
                    .bytes[0x2d];
                let expected = if owner == 0 {
                    None
                } else {
                    Some(u32::from_le_bytes(
                        players[usize::from(owner) - 1].bytes[0x14c..0x150]
                            .try_into()
                            .unwrap(),
                    ))
                };
                assert_eq!(building.saved_owner_character, expected);
            }
            for building in &scene.inspection_buildings {
                if let Some(b) = building.business() {
                    assert_eq!(b.business_type, businesses[b.slot].business_type());
                }
            }
            let mut state = assets.state(&scene).unwrap().unwrap();
            // The production host attaches the retained manager snapshot;
            // this saved-scene test supplies the original load selection.
            state.player.current = crate::saved_current_player::normal_load(&original)
                .unwrap()
                .map(|current| current.slot);
            state.attach_people(
                crate::city_people::Report::from_save(&original, &PeImage::parse(&exe).unwrap())
                    .unwrap(),
            );
            assert!(state.city_info && state.open);
            state.attach_prestige(Some(
                crate::city_prestige::Prestige::from_save(
                    &original,
                    &openmt2001::board::Board::from_v14(&PeImage::parse(&exe).unwrap()).unwrap(),
                )
                .unwrap(),
            ));
            state.attach_ownership(Some(
                crate::city_ownership::Ownership::from_save(&original).unwrap(),
            ));
            state.attach_rights(crate::city_rights::Rights::from_save(&original).unwrap());
            for (point, id) in city_points.into_iter().zip(1150..=1153) {
                assert_eq!(state.icon_tooltip_at(&assets, point), Some(id));
            }
            state.mouse(&assets, &scene, Some(city_points[3]), true);
            state.mouse(&assets, &scene, Some(city_points[3]), false);
            assert!(state.ownership_mode);
            let ownership = assets.prepare(&renderer, &state, &scene).unwrap();
            #[cfg(feature = "capture")]
            if let Ok(prefix) = std::env::var("OPENMT2001_CITY_OWNERSHIP_CAPTURE") {
                capture(
                    &renderer,
                    &ownership,
                    &scene,
                    &format!(
                        "{prefix}-{}.png",
                        if name == "OPENMT2001_SAVE_ONE" {
                            "one"
                        } else {
                            "two"
                        }
                    ),
                );
            }
            let _ = ownership;
            state.mouse(&assets, &scene, Some(city_points[0]), true);
            state.mouse(&assets, &scene, Some(city_points[0]), false);
            assert!(!state.ownership_mode);
            let actual = state.ownership.take();
            state.ownership = Some(crate::city_ownership::Ownership {
                badges: actual.as_ref().unwrap().badges,
                groups: vec![(0..30).collect(), vec![]],
            });
            state.ownership_mode = true;
            // Row 1 (below the first player's heading) is the first block.
            let layout = assets.city_report_layout();
            let row = layout.list.line(1, false);
            let point = [
                (row[0] + 20.) as i32 * 2,
                ((row[1] + row[3]) * 0.5) as i32 * 2,
            ];
            state.mouse(&assets, &scene, Some(point), true);
            state.mouse(&assets, &scene, Some(point), false);
            assert_eq!(state.take_category_selection(), Some(0));
            assert_eq!(state.city_selection[1], Some(0));
            state.scroll(&assets, 100);
            let rows = super::navigator_report::city_rows(&state).len();
            assert_eq!(rows, 1 + 30 + 1 + 1);
            assert_eq!(state.city_scroll(), layout.maximum(rows));
            assert!(state.city_scroll() > 0);
            if let Some(path) = openmt2001::fixtures::optional("OWNERSHIP_SYNTHETIC") {
                let bytes = std::fs::read(path).unwrap();
                let diagnostic = openmt2001::save::SaveFile::parse(&bytes).unwrap();
                let old = std::mem::replace(
                    &mut scene.saved_players,
                    diagnostic
                        .players()
                        .unwrap()
                        .iter()
                        .map(|p| *p.bytes)
                        .collect(),
                );
                let old_player = std::mem::replace(
                    &mut state.player,
                    crate::player_info::State::new(&scene.saved_players).unwrap(),
                );
                state.ownership =
                    Some(crate::city_ownership::Ownership::from_save(&diagnostic).unwrap());
                *state.city_scroll_mut() = 0;
                // Diagnostic palette exposure: actual saved badges remain unchanged.
                for (i, id) in state
                    .prestige
                    .as_ref()
                    .unwrap()
                    .overlay_categories
                    .iter()
                    .take(10)
                    .enumerate()
                {
                    state.ownership.as_mut().unwrap().badges[*id].character = Some(i);
                    state.ownership.as_mut().unwrap().badges[*id].remaining =
                        [1, 9, 10, 99, 100, 1000, 4, 6, 25, 50][i];
                }
                state.select_poll_category(Some(8));
                let prepared = assets.prepare(&renderer, &state, &scene).unwrap();
                #[cfg(feature = "capture")]
                if let Ok(prefix) = std::env::var("OPENMT2001_CITY_OWNERSHIP_CAPTURE") {
                    capture(
                        &renderer,
                        &prepared,
                        &scene,
                        &format!("{prefix}-diagnostic.png"),
                    );
                }
                let _ = prepared;
                state.player = old_player;
                scene.saved_players = old;
            }
            state.ownership = actual;
            state.ownership_mode = false;
            *state.city_scroll_mut() = 0;
            state.attach_prestige(Some(
                crate::city_prestige::Prestige::from_save(
                    &original,
                    &openmt2001::board::Board::from_v14(&PeImage::parse(&exe).unwrap()).unwrap(),
                )
                .unwrap(),
            ));
            state.mouse(&assets, &scene, Some(city_points[2]), true);
            assert!(!state.rights_mode);
            state.mouse(&assets, &scene, Some(city_points[2]), false);
            assert!(state.rights_mode && !state.ownership_mode && !state.prestige_mode);
            let prepared = assets.prepare(&renderer, &state, &scene).unwrap();
            #[cfg(feature = "capture")]
            if let Ok(prefix) = std::env::var("OPENMT2001_CITY_RIGHTS_CAPTURE") {
                capture(
                    &renderer,
                    &prepared,
                    &scene,
                    &format!(
                        "{prefix}-{}.png",
                        if name == "OPENMT2001_SAVE_ONE" {
                            "one"
                        } else {
                            "two"
                        }
                    ),
                );
            }
            // Exercise owned/other-owner locked and timed rights in an explicitly diagnostic view.
            if name == "OPENMT2001_SAVE_ONE" {
                let saved = state.rights.as_ref().unwrap().categories;
                for (i, c) in state
                    .rights
                    .as_mut()
                    .unwrap()
                    .categories
                    .iter_mut()
                    .enumerate()
                {
                    c.mode = if i % 3 == 0 {
                        2
                    } else if i % 3 == 1 {
                        0
                    } else {
                        1
                    };
                    c.owner = if i % 2 == 0 { 1 } else { 2 };
                    c.remaining = [9, 10, 100][i % 3];
                }
                let prepared = assets.prepare(&renderer, &state, &scene).unwrap();
                #[cfg(feature = "capture")]
                if let Ok(prefix) = std::env::var("OPENMT2001_CITY_RIGHTS_CAPTURE") {
                    capture(
                        &renderer,
                        &prepared,
                        &scene,
                        &format!("{prefix}-diagnostic.png"),
                    );
                }
                let _ = prepared;
                state.rights.as_mut().unwrap().categories = saved;
            }
            let _ = prepared;
            state.mouse(&assets, &scene, Some(city_points[1]), true);
            state.mouse(&assets, &scene, Some(city_points[1]), false);
            assert!(state.prestige_mode);
            state.mouse(&assets, &scene, Some([150, 170]), true);
            state.mouse(&assets, &scene, Some([150, 170]), false);
            assert_eq!(state.take_category_selection(), Some(29));
            for bottom in [false, true] {
                if bottom {
                    state.scroll(&assets, 100);
                }
                let prepared = assets.prepare(&renderer, &state, &scene).unwrap();
                #[cfg(feature = "capture")]
                if let Ok(prefix) = std::env::var("OPENMT2001_CITY_PRESTIGE_CAPTURE") {
                    capture(
                        &renderer,
                        &prepared,
                        &scene,
                        &format!(
                            "{prefix}-{}-{}.png",
                            if name == "OPENMT2001_SAVE_ONE" {
                                "one"
                            } else {
                                "two"
                            },
                            if bottom { "bottom" } else { "top" }
                        ),
                    );
                }
                let _ = prepared;
            }
            state.mouse(&assets, &scene, Some(city_points[0]), true);
            state.mouse(&assets, &scene, Some(city_points[0]), false);
            assert!(!state.prestige_mode && !state.ownership_mode);

            let footprints = assets.footprints(&state, &scene).unwrap();
            assert_eq!(
                footprints.vertices.len(),
                scene.inspection_buildings.len() * 6
            );
            for (building, vertices) in scene
                .inspection_buildings
                .iter()
                .zip(footprints.vertices.as_chunks::<6>().0)
            {
                let color =
                    owner_color(&assets.owner_palette, building.saved_owner_character).unwrap();
                let rgb = [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.);
                assert!(vertices.iter().all(|vertex| vertex[3..6] == rgb));
            }
            for mode in 0..4 {
                assert_eq!(state.people_mode, mode);
                let prepared = assets.prepare(&renderer, &state, &scene).unwrap();
                #[cfg(feature = "capture")]
                if let Ok(prefix) = std::env::var("OPENMT2001_PEOPLE_MARKER_CAPTURE") {
                    capture(
                        &renderer,
                        &prepared,
                        &scene,
                        &format!(
                            "{prefix}-{}-{mode}.png",
                            if name == "OPENMT2001_SAVE_ONE" {
                                "one"
                            } else {
                                "two"
                            }
                        ),
                    );
                }
                let _ = prepared;
                state.mouse(&assets, &scene, Some(people_points[1]), true);
                assert_eq!(state.people_mode, mode);
                assert!(matches!(state.hover, Some(Action::PeopleStep(true))));
                state.mouse(&assets, &scene, Some(people_points[1]), false);
            }
            assert_eq!(state.people_mode, 0);
            state.mouse(&assets, &scene, Some(people_points[0]), true);
            state.mouse(&assets, &scene, Some(people_points[0]), false);
            assert_eq!(state.people_mode, 3);
            state.mouse(&assets, &scene, Some(people_points[1]), true);
            state.mouse(&assets, &scene, Some(people_points[1]), false);
            assert_eq!(state.people_mode, 0);
            let people = assets.prepare(&renderer, &state, &scene).unwrap();
            #[cfg(feature = "capture")]
            if let Ok(prefix) = std::env::var("OPENMT2001_CITY_PEOPLE_CAPTURE") {
                capture(
                    &renderer,
                    &people,
                    &scene,
                    &format!(
                        "{prefix}-{}.png",
                        if name == "OPENMT2001_SAVE_ONE" {
                            "one"
                        } else {
                            "two"
                        }
                    ),
                );
            }
            let _ = people;
            // 0x40d080 creates this region as a tab child, using descriptor
            // 0x53373c. 0x411860 keeps the active tab selected; the separate
            // parent toggle at 0x43bf70 does not run for this child action.
            assert_eq!(assets.hit(&state, [32, 130]), Action::City);
            for _ in 0..2 {
                state.mouse(&assets, &scene, Some([32, 130]), true);
                state.mouse(&assets, &scene, Some([32, 130]), false);
                assert!(state.open);
                assert!(state.city_info);
            }
            state.mouse(&assets, &scene, Some([32, 178]), true);
            state.mouse(&assets, &scene, Some([32, 178]), false);
            assert!(state.player_info && !state.city_info && state.open);
            state.mouse(&assets, &scene, Some([32, 130]), true);
            state.mouse(&assets, &scene, Some([32, 130]), false);
            assert!(state.city_info && !state.player_info && state.open);
            state.attach_polls(Some(
                openmt2001::consumer_poll::Poll::from_save(&original).unwrap(),
            ));
            state.mouse(&assets, &scene, Some([32, 274]), true);
            state.mouse(&assets, &scene, Some([32, 274]), false);
            assert!(state.poll_info && state.open && !state.city_info);
            for category in [None, Some(8), Some(0)] {
                state.select_poll_category(category);
                let prepared = assets.prepare(&renderer, &state, &scene).unwrap();
                // 0x41109f enables footprints on Commission Poll; the
                // category selection at 0x411d00 leaves that flag alone.
                // Retain the owner-coloured quads checked on People above.
                let poll_footprints = assets.footprints(&state, &scene).unwrap();
                assert_eq!(poll_footprints.vertices, footprints.vertices);
                assert_eq!(poll_footprints.alpha, footprints.alpha);
                #[cfg(feature = "capture")]
                if let Ok(prefix) = std::env::var("OPENMT2001_CONSUMER_POLLS_CAPTURE") {
                    capture(
                        &renderer,
                        &prepared,
                        &scene,
                        &format!(
                            "{prefix}-{}-{}.png",
                            if name == "OPENMT2001_SAVE_ONE" {
                                "one"
                            } else {
                                "two"
                            },
                            category.map_or("none".into(), |i| i.to_string())
                        ),
                    );
                }
                let _ = prepared;
            }
            // Host coordinates are twice original UI coordinates; press/release must agree.
            state.mouse(&assets, &scene, Some([32, 224]), true);
            state.mouse(&assets, &scene, Some([32, 224]), false);
            assert!(state.open);
            state.refresh_scene(&scene);
            assert!(state.my_business);
            let oracle = fs::read(openmt2001::fixtures::path("NATIVE_OWNED_LOCATOR")).unwrap();
            assert_eq!(&oracle[..8], b"MTOWNLOC");
            let mut at = 8;
            let word = |at: &mut usize| {
                let value = u32::from_le_bytes(oracle[*at..*at + 4].try_into().unwrap());
                *at += 4;
                value
            };
            let mut compared = false;
            for _ in 0..word(&mut at) {
                let length = word(&mut at) as usize;
                let filename = &oracle[at..at + length];
                at += length;
                let current = word(&mut at) as usize;
                let expected = (0..word(&mut at))
                    .map(|_| (word(&mut at), word(&mut at)))
                    .collect::<Vec<_>>();
                if filename
                    != std::path::Path::new(&openmt2001::fixtures::path(name))
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .as_bytes()
                    || Some(current) != state.player.current
                {
                    continue;
                }
                let actual = state
                    .owned_rows
                    .iter()
                    .map(|row| {
                        let label = if row.label != u32::MAX && row.label & 0x8000_0000 != 0 {
                            board
                                .blocks
                                .iter()
                                .find(|b| b.id == (row.label & 0x7fff_ffff) as usize)
                                .unwrap()
                                .text_id
                        } else {
                            row.label
                        };
                        (
                            label,
                            row.building.map_or(u32::MAX, |building| {
                                scene.inspection_buildings[building].saved_slot.unwrap() as u32
                            }),
                        )
                    })
                    .collect::<Vec<_>>();
                assert_eq!(actual, expected, "native4138b0 {name}");
                compared = true;
            }
            assert!(
                compared,
                "supplied save/current manager is present in original oracle"
            );

            for (row, entry) in state.owned_rows.clone().iter().enumerate() {
                let Some(building) = entry.building else {
                    continue;
                };
                state.owned_scroll = row;
                let point = [
                    (assets.list[0] * 2. + 6.) as i32,
                    (assets.owned_list()[1] * 2. + 8.) as i32,
                ];
                assert_eq!(state.tutorial_control_at(&assets, Some(point)), Some(30));
                state.mouse(&assets, &scene, Some(point), true);
                assert_eq!(state.mouse(&assets, &scene, None, false), None);
                assert_eq!(state.take_tutorial_control(), None);
                state.mouse(&assets, &scene, Some(point), true);
                assert_eq!(
                    state.mouse(&assets, &scene, Some(point), false),
                    Some(building)
                );
                assert_eq!(state.take_tutorial_control(), Some(6));
                let record = &scene.inspection_buildings[building]
                    .business()
                    .unwrap()
                    .record;
                assert_eq!(usize::from(record[0xa]), state.player.current.unwrap() + 1);
            }
            state.owned_scroll = 0;
            let owned_panel = assets.prepare(&renderer, &state, &scene).unwrap();
            #[cfg(feature = "capture")]
            if let Ok(prefix) = std::env::var("OPENMT2001_LOCATOR_CAPTURE") {
                capture(
                    &renderer,
                    &owned_panel,
                    &scene,
                    &format!(
                        "{prefix}-owned-{}.png",
                        if name == "OPENMT2001_SAVE_ONE" {
                            "one"
                        } else {
                            "two"
                        }
                    ),
                );
            }
            let _ = owned_panel;
            state.mouse(&assets, &scene, Some(city_points[1]), true);
            state.mouse(&assets, &scene, Some(city_points[1]), false);
            assert!(!state.my_business && !state.commodity);
            let header = [
                (assets.list[0] * 2. + 6.) as i32,
                (assets.list[1] * 2. + 4.) as i32,
            ];
            state.mouse(&assets, &scene, Some(header), true);
            state.mouse(&assets, &scene, Some(header), false);
            assert_eq!(state.selected, None);
            let apartment_row = state.rows.iter().position(|row| row.kind == 42).unwrap();
            // Font3 rows use the measured pitch (40e320/430b50), so choose
            // their centre before converting to integer window coordinates.
            let apartment = mouse_center(
                report_text::Layout {
                    bounds: assets.list,
                }
                .line(apartment_row - state.scroll, false),
            );
            state.mouse(&assets, &scene, Some(apartment), true);
            state.service_held(&assets, Some(apartment));
            state.mouse(&assets, &scene, Some(apartment), false);
            assert_eq!(state.selected, Some(42));
            let prepared = assets.prepare(&renderer, &state, &scene).unwrap();
            #[cfg(feature = "capture")]
            if let Ok(prefix) = std::env::var("OPENMT2001_LOCATOR_CAPTURE") {
                capture(
                    &renderer,
                    &prepared,
                    &scene,
                    &format!(
                        "{prefix}-{}.png",
                        if name == "OPENMT2001_SAVE_ONE" {
                            "one"
                        } else {
                            "two"
                        }
                    ),
                );
            }
            #[cfg(not(feature = "capture"))]
            let _ = prepared;
            let entries = state
                .rows
                .iter()
                .filter(|r| r.kind != u32::MAX)
                .map(|r| r.kind)
                .collect::<Vec<_>>();
            let mut nonempty = 0;
            for kind in entries {
                state.selected = Some(kind);
                let expected = scene
                    .inspection_buildings
                    .iter()
                    .enumerate()
                    .filter_map(|(i, b)| {
                        b.business().filter(|b| b.business_type == kind).map(|_| i)
                    })
                    .collect::<Vec<_>>();
                assert_eq!(state.matches(&scene), expected);
                if !expected.is_empty() {
                    nonempty += 1;
                }
            }
            if name == "OPENMT2001_SAVE_ONE" {
                assert!(nonempty >= 2);
            }
            state.scroll(&assets, 1000);
            // 0x4326d0 permits the terminal viewport's blank bottom slot;
            // 0x431ba0 / 0x440950 use the full list height for its row metric.
            assert_eq!(
                state.scroll,
                state
                    .rows
                    .len()
                    .saturating_add(1)
                    .saturating_sub(assets.visible())
            );
            assets.prepare(&renderer, &state, &scene).unwrap();
            state.mouse(&assets, &scene, Some([32, 224]), true);
            state.cancel_press();
            state.mouse(&assets, &scene, Some([32, 224]), false);
            assert!(state.open);
            state.mouse(&assets, &scene, Some(city_points[2]), true);
            state.mouse(&assets, &scene, Some(city_points[2]), false);
            assert!(state.commodity);
            assert_eq!(state.selected, None);
            let mut commodity_matches = 0;
            let entries = state
                .rows
                .iter()
                .filter(|r| r.kind != u32::MAX)
                .map(|r| r.kind)
                .collect::<Vec<_>>();
            for id in entries {
                state.selected = Some(id);
                let expected = scene
                    .inspection_buildings
                    .iter()
                    .enumerate()
                    .filter_map(|(i, b)| {
                        b.business()
                            .filter(|b| {
                                economy
                                    .commodity_mask(b.business_type)
                                    .is_some_and(|m| m & (1 << id) != 0)
                            })
                            .map(|_| i)
                    })
                    .collect::<Vec<_>>();
                assert_eq!(state.matches(&scene), expected);
                if !expected.is_empty() {
                    commodity_matches += 1;
                }
            }
            // Actual row hit selects a saved offered commodity (or the first available on an empty city).
            let id = scene
                .inspection_buildings
                .iter()
                .filter_map(|b| b.business())
                .filter_map(|b| economy.commodity_mask(b.business_type))
                .find(|m| *m != 0)
                .map(|m| m.trailing_zeros())
                .unwrap_or(state.rows[1].kind);
            let row = state.rows.iter().position(|r| r.kind == id).unwrap();
            state.scroll = row.saturating_sub(3);
            let point = [
                (assets.list[0] * 2. + 6.) as i32,
                (assets.list[1] * 2.
                    + (row - state.scroll) as f32 * report_text::ROW_PITCH * 2.
                    + 8.) as i32,
            ];
            state.mouse(&assets, &scene, Some(point), true);
            state.service_held(&assets, Some(point));
            state.mouse(&assets, &scene, Some(point), false);
            assert_eq!(state.selected, Some(id));
            let prepared = assets.prepare(&renderer, &state, &scene).unwrap();
            #[cfg(feature = "capture")]
            if let Ok(prefix) = std::env::var("OPENMT2001_LOCATOR_CAPTURE") {
                capture(
                    &renderer,
                    &prepared,
                    &scene,
                    &format!(
                        "{prefix}-commodity-{}.png",
                        if name == "OPENMT2001_SAVE_ONE" {
                            "one"
                        } else {
                            "two"
                        }
                    ),
                );
            }
            #[cfg(not(feature = "capture"))]
            let _ = prepared;
            let selected = state.selected;
            state.mouse(&assets, &scene, Some(city_points[1]), true);
            state.mouse(&assets, &scene, Some(city_points[1]), false);
            assert!(!state.commodity);
            state.mouse(&assets, &scene, Some(city_points[2]), true);
            state.mouse(&assets, &scene, Some(city_points[2]), false);
            assert_eq!(state.selected, selected);
            state.mouse(&assets, &scene, Some([32, 176]), true);
            state.mouse(&assets, &scene, Some([32, 176]), false);
            assert!(state.player_info && state.open);
            assert!(state.player.today);
            assert_eq!(
                state.player.players.len(),
                scene.saved_players.iter().filter(|p| p[0xc] == 1).count()
            );
            let prepared = assets.prepare(&renderer, &state, &scene).unwrap();
            #[cfg(feature = "capture")]
            if let Ok(prefix) = std::env::var("OPENMT2001_PLAYER_REPORT_CAPTURE")
                .or_else(|_| std::env::var("OPENMT2001_LOCATOR_CAPTURE"))
            {
                capture(
                    &renderer,
                    &prepared,
                    &scene,
                    &format!(
                        "{prefix}-player-{}.png",
                        if name == "OPENMT2001_SAVE_ONE" {
                            "one"
                        } else {
                            "two"
                        }
                    ),
                );
            }
            #[cfg(not(feature = "capture"))]
            let _ = prepared;
            // Explicit synthetic roster exercises all new character hit regions;
            // actual-save captures above retain the original active flags/identity.
            if name == "OPENMT2001_SAVE_ONE" {
                let original_players = scene.saved_players.clone();
                let mut synthetic = vec![original_players[0]; 3];
                for (i, player) in synthetic.iter_mut().enumerate() {
                    player[0xc] = 1;
                    player[0x14c..0x150].copy_from_slice(&(i as u32).to_le_bytes());
                    player[0x154..].fill(0);
                    player[0x154] = b'A' + i as u8;
                }
                let old_player = std::mem::replace(
                    &mut state.player,
                    crate::player_info::State::new(&synthetic).unwrap(),
                );
                scene.saved_players = synthetic;
                let old_owner = state.rights.as_ref().unwrap().owner_number;
                state.rights.as_mut().unwrap().owner_number = 3;
                assert_eq!(state.player_display_order(), [2, 0, 1]);
                for (position, slot) in [2, 0, 1].into_iter().enumerate() {
                    let b = assets.city_layout.buttons[position];
                    let point = [(b[0] + b[2]) as i32, (b[1] + b[3]) as i32];
                    assert_eq!(
                        state.player_hint_at(&assets, point),
                        Some((position, &[b'A' + position as u8][..]))
                    );
                    state.mouse(&assets, &scene, Some(point), true);
                    state.mouse(&assets, &scene, Some(point), false);
                    assert_eq!(state.player.players[state.player.selected], slot);
                    assets.prepare(&renderer, &state, &scene).unwrap();
                }
                let selected = state.player.selected;
                state.mouse(&assets, &scene, Some([86, 86]), true);
                state.mouse(&assets, &scene, None, false);
                assert_eq!(state.player.selected, selected);
                state.rights.as_mut().unwrap().owner_number = old_owner;
                state.player = old_player;
                scene.saved_players = original_players;
            }
            state.mouse(&assets, &scene, Some([300, 164]), true);
            state.mouse(&assets, &scene, Some([300, 164]), false);
            assert!(!state.player.today);
            if let Some(&player) = state.player.players.get(state.player.selected) {
                assert_eq!(
                    state.player.rows,
                    crate::player_info::report(&scene.saved_players[player], false).unwrap()
                );
            }
            state.scroll(&assets, 1000);
            assert_eq!(
                state.player.scroll,
                openmt2001::frontend_list::rich_scroll_maximum(
                    state.player.line_count(),
                    state.player.visible_rows
                )
            );
            assets.prepare(&renderer, &state, &scene).unwrap();
            state.mouse(&assets, &scene, Some([32, 224]), true);
            state.mouse(&assets, &scene, Some([32, 224]), false);
            assert!(!state.player_info && state.open);
            assert_eq!(state.selected, selected);
            println!(
                "{name}: {commodity_matches} nonempty commodity types, selected{id}; {} active saved report players",
                state.player.players.len()
            );
            if name == "OPENMT2001_SAVE_ONE" {
                let mut retail = 0;
                let mut apartments = 0;
                // 0x40c890 toggles the retained history choices; 0x40c480 /
                // 0x40c500 preserve them across navigation and close/reopen.
                let mut previous_apartment = false;
                let apartment_values = |building: usize, previous| {
                    let record = &scene.inspection_buildings[building]
                        .business()
                        .unwrap()
                        .record;
                    // 0x40b1d0 reads the selected periods from this building's
                    // supplied record, rather than assuming a fixed occupancy.
                    let row = crate::business_adjustment::Apartment::from_record(
                        record, previous, previous,
                    )
                    .unwrap();
                    (row.tenants, row.total_rent)
                };
                let shown_apartment = |panel: &crate::business_adjustment::State| {
                    let row = panel.apartment.as_ref().unwrap();
                    (row.tenants, row.total_rent)
                };
                for building in 0..scene.inspection_buildings.len() {
                    if let Some(mut panel) = adjustment.open(&scene, building).unwrap() {
                        panel.prepare(&adjustment, &renderer).unwrap();
                        let apartment = panel.apartment.is_some();
                        assert!(apartment || !panel.rows.is_empty());
                        #[cfg(feature = "capture")]
                        if let Ok(prefix) = std::env::var("OPENMT2001_LOCATOR_CAPTURE")
                            && if apartment {
                                apartments < 2
                            } else {
                                retail < 2
                            }
                        {
                            capture(
                                &renderer,
                                panel.prepared.as_ref().unwrap(),
                                &scene,
                                &format!("{prefix}-adjustment-{building}.png"),
                            );
                        }
                        if apartment {
                            assert_eq!(
                                shown_apartment(&panel),
                                apartment_values(building, previous_apartment)
                            );
                            for point in [[619, 475], [1042, 475]] {
                                panel.pointer(&adjustment, Some(point));
                                assert!(!panel.mouse(true));
                                assert!(!panel.mouse(false));
                            }
                            previous_apartment = !previous_apartment;
                            panel.prepare(&adjustment, &renderer).unwrap();
                            assert_eq!(
                                shown_apartment(&panel),
                                apartment_values(building, previous_apartment)
                            );
                            #[cfg(feature = "capture")]
                            if let Ok(prefix) = std::env::var("OPENMT2001_LOCATOR_CAPTURE")
                                && apartments == 0
                            {
                                capture(
                                    &renderer,
                                    panel.prepared.as_ref().unwrap(),
                                    &scene,
                                    &format!("{prefix}-apartment-yesterday.png"),
                                );
                            }
                            // Release outside must leave the selected history untouched.
                            panel.pointer(&adjustment, Some([619, 475]));
                            assert!(!panel.mouse(true));
                            panel.pointer(&adjustment, None);
                            assert!(!panel.mouse(false));
                            assert_eq!(
                                shown_apartment(&panel),
                                apartment_values(building, previous_apartment)
                            );
                        }
                        if apartment && apartments == 0 {
                            panel.pointer(&adjustment, Some([86, 418]));
                            assert!(!panel.mouse(true));
                            assert!(!panel.mouse(false));
                            let target = panel.requested_building.take().unwrap();
                            assert_ne!(target, building);
                            panel = adjustment.navigate(&scene, &panel, target).unwrap();
                            assert_eq!(panel.building, target);
                            assert_eq!(
                                shown_apartment(&panel),
                                apartment_values(target, previous_apartment)
                            );
                            panel.prepare(&adjustment, &renderer).unwrap();
                            #[cfg(feature = "capture")]
                            if let Ok(prefix) = std::env::var("OPENMT2001_LOCATOR_CAPTURE") {
                                capture(
                                    &renderer,
                                    panel.prepared.as_ref().unwrap(),
                                    &scene,
                                    &format!("{prefix}-apartment-previous.png"),
                                );
                            }
                        }
                        if !apartment && retail == 0 {
                            let previous_name = panel.name;
                            panel.pointer(&adjustment, Some([86, 216]));
                            assert!(!panel.mouse(true));
                            assert!(!panel.mouse(false));
                            let target = panel.requested_building.take().unwrap();
                            panel = adjustment.navigate(&scene, &panel, target).unwrap();
                            assert_ne!(panel.name, previous_name);
                            assert!(!panel.rows.is_empty());
                            panel.prepare(&adjustment, &renderer).unwrap();
                            #[cfg(feature = "capture")]
                            if let Ok(prefix) = std::env::var("OPENMT2001_LOCATOR_CAPTURE") {
                                capture(
                                    &renderer,
                                    panel.prepared.as_ref().unwrap(),
                                    &scene,
                                    &format!("{prefix}-retail-previous.png"),
                                );
                            }
                        }
                        panel.pointer(&adjustment, Some([1200, 565]));
                        assert!(!panel.mouse(true));
                        assert!(panel.mouse(false));
                        if apartment {
                            apartments += 1;
                        } else {
                            retail += 1;
                        }
                    }
                }
                assert_eq!(retail, 6);
                assert_eq!(apartments, 9);
                let mut prompt = crate::prompt::State::default();
                for title in (1898..1916).step_by(2) {
                    let request = crate::prompt::Request {
                        script: None,
                        dialog: None,
                        card: None,
                        title,
                        body: title + 1,
                        dismissal_id: title + 100,
                    };
                    assert_eq!(prompt.submit(request.clone()), None);
                    let prepared = prompts.prepare(&renderer, &prompt).unwrap();
                    #[cfg(feature = "capture")]
                    if let Ok(prefix) = std::env::var("OPENMT2001_LOCATOR_CAPTURE")
                        && (title == 1898 || title == 1908)
                    {
                        capture(
                            &renderer,
                            &prepared,
                            &scene,
                            &format!("{prefix}-prompt-{title}.png"),
                        );
                    }
                    let _ = prepared;
                    prompt.cursor([0., 0.]);
                    assert_eq!(prompt.left_button(true, prompts.button), None);
                    assert_eq!(prompt.left_button(false, prompts.button), None);
                    assert_eq!(prompt.request(), Some(request.clone()));
                    prompt.cursor([
                        (prompts.button[0] + prompts.button[2]) * 0.5,
                        (prompts.button[1] + prompts.button[3]) * 0.5,
                    ]);
                    assert_eq!(prompt.left_button(true, prompts.button), None);
                    assert_eq!(
                        prompt.left_button(false, prompts.button),
                        Some(request.dismissal_id)
                    );
                    assert_eq!(prompt.request(), None);
                }
            }
            println!(
                "{name}: {} retained buildings, {nonempty} nonempty Locator types",
                scene.inspection_buildings.len()
            );
        }
    }
    #[cfg(feature = "capture")]
    fn capture(renderer: &Renderer, panel: &PreparedScene, scene: &Scene, path: &str) {
        crate::capture_test::capture(renderer, Some(panel), scene, path);
    }
    #[test]
    #[ignore = "requires original saved catalog and native list oracle"]
    fn matches_native_locator() {
        for name in [
            "OPENMT2001_NATIVE_LOCATOR",
            "OPENMT2001_NATIVE_LOCATOR_SECOND",
        ] {
            let bytes = fs::read(openmt2001::fixtures::path(name)).unwrap();
            assert_eq!(&bytes[..8], b"MTLOC001");
            let mut at = 8;
            let catalog = BusinessCatalog::from_rows(std::array::from_fn(|_| {
                let r = bytes[at..at + 116].try_into().unwrap();
                at += 116;
                r
            }));
            let mut word = || {
                let v = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
                at += 4;
                v
            };
            let order = std::array::from_fn(|_| word());
            let count = word();
            let expected = (0..count)
                .map(|_| Row {
                    label: word(),
                    kind: word(),
                })
                .collect::<Vec<_>>();
            assert_eq!(rows(&catalog, &order).unwrap(), expected);
            // Native branch captures independently establish exact type equality, including vacant type MAX.
            let count = word();
            for _ in 0..count {
                let kind = word();
                let selected = word();
                let blink = word();
                let color = word();
                assert_eq!(
                    color,
                    type_color(
                        0xff123456,
                        kind,
                        Some(selected),
                        if blink != 0 { 17 } else { 0 }
                    )
                );
            }
            assert_eq!(at, bytes.len());
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod refresh_ui_tests {
    use super::*;
    #[test]
    fn commission_poll_categories_retain_footprints_without_locator_highlights() {
        let mut state = fresh();
        state.poll_info = true;
        // City Information subtab choices survive switching to Poll.
        state.prestige_mode = true;
        state.ownership_mode = true;
        for open in [true, false, true] {
            state.open = open;
            for category in [None, Some(8), Some(0)] {
                state.select_poll_category(category);
                // 0x41109f enables the flag consumed at 0x4b7876;
                // 0x411d00 changes the selected category, not this flag.
                let layers = state.map_layers();
                assert_eq!(layers.footprints, open);
                assert!(!layers.locate_highlight);
            }
        }
    }

    #[test]
    fn city_view_map_layers_follow_each_page_and_locator_tab() {
        let mut state = fresh();
        for page in [Action::City, Action::Player, Action::Toggle, Action::Poll] {
            state.city_info = page == Action::City;
            state.player_info = page == Action::Player;
            state.poll_info = page == Action::Poll;
            for tab in 0..3 {
                state.my_business = tab == 0;
                state.commodity = tab == 2;
                for open in [false, true] {
                    state.open = open;
                    assert_eq!(
                        state.map_layers(),
                        MapLayers {
                            labels_and_icons: open,
                            citizen_dots: open,
                            footprints: open,
                            locate_highlight: open && page == Action::Toggle,
                            poll_highlight: open && page == Action::Poll,
                        },
                        "page {page:?}, Locator tab {tab}, open {open}"
                    );
                }
            }
        }
    }

    #[test]
    fn city_information_footprints_follow_subtab() {
        let mut state = fresh();
        state.city_info = true;
        for mode in 0..4 {
            state.prestige_mode = mode == 1;
            state.rights_mode = mode == 2;
            state.ownership_mode = mode == 3;
            for open in [false, true] {
                state.open = open;
                assert_eq!(
                    state.map_layers(),
                    MapLayers {
                        labels_and_icons: open,
                        citizen_dots: open,
                        footprints: open && (mode == 0 || mode == 2),
                        locate_highlight: false,
                        poll_highlight: false,
                    },
                    "City Information mode {mode}, open {open}"
                );
            }
        }
    }

    #[test]
    fn city_view_side_icon_cursor_is_hand_for_all_four_available_controls() {
        let mut state = fresh();
        state.attach_people(report(1));
        state.player.players = vec![0];
        state.saved_panels = true;
        state.attach_polls(Some(std::array::from_fn(|_| Default::default())));
        for open in [false, true] {
            state.open = open;
            for (point, action) in [
                ([16., 65.], Action::City),
                ([16., 89.], Action::Player),
                ([16., 113.], Action::Toggle),
                ([16., 137.], Action::Poll),
            ] {
                assert_eq!(state.side_icon_at(point), Some(action));
                assert_eq!(
                    crate::cursor::control_kind(state.side_icon_at(point).is_some()),
                    3
                );
            }
        }
        let state = fresh();
        for point in [
            [16., 65.],
            [16., 89.],
            [16., 113.],
            [16., 137.],
            [100., 65.],
        ] {
            assert_eq!(
                crate::cursor::control_kind(state.side_icon_at(point).is_some()),
                0
            );
        }
    }

    #[test]
    fn city_icon_background_selects_each_open_page_before_hover_and_press() {
        let backgrounds = [191, 192, 193, 194].map(|texture| {
            let mut surface = Surface::solid();
            surface.pixels = vec![texture, 0, 0, 255];
            surface
        });
        let actions = [Action::City, Action::Player, Action::Toggle, Action::Poll];
        let mut state = fresh();
        state.open = true;
        for page in actions {
            state.city_info = page == Action::City;
            state.player_info = page == Action::Player;
            state.poll_info = page == Action::Poll;
            for hovered in [
                None,
                Some(Action::City),
                Some(Action::Player),
                Some(Action::Toggle),
                Some(Action::Poll),
            ] {
                state.hover = hovered;
                for pressed in [None, hovered, Some(page)] {
                    state.pressed = pressed;
                    for action in actions {
                        let expected = if action == page {
                            194
                        } else if hovered == Some(action) {
                            if pressed == Some(action) { 192 } else { 193 }
                        } else {
                            191
                        };
                        assert_eq!(
                            state.city_icon_background(&backgrounds, action).pixels[0],
                            expected,
                            "page {page:?}, icon {action:?}, hover {hovered:?}, press {pressed:?}"
                        );
                    }
                }
            }
            state.open = false;
            state.hover = None;
            state.pressed = None;
            for action in actions {
                assert_eq!(
                    state.city_icon_background(&backgrounds, action).pixels[0],
                    191
                );
            }
            state.open = true;
        }
    }
    #[test]
    fn locator_type_selection_keeps_admission_without_tutorial_event() {
        for kind in 0..45 {
            assert_eq!(tutorial_control(Action::Select(kind)), Some(31));
            assert_eq!(tutorial_event(Action::Select(kind)), None);
        }
        for (action, event) in [
            (Action::Mode(1), 25),
            (Action::Mode(2), 26),
            (Action::Toggle, 22),
        ] {
            assert_eq!(tutorial_event(action), Some(event));
        }
    }
    pub fn fresh() -> Locator {
        Locator {
            strategic_state: None,
            activity: Default::default(),
            city_info: false,
            city_people: None,
            people_mode: 0,
            people_white: false,
            polls: None,
            poll_category: None,
            world_hover_category: None,
            bracket_visible: true,
            poll_info: false,
            ownership: None,
            rights: None,
            rights_mode: false,
            ownership_mode: false,
            prestige: None,
            prestige_mode: false,
            ownership_scroll: 0,
            prestige_scroll: 0,
            city_selection: [None; 2],
            animation_tick: 0,
            hover_tick: 0,
            city_visible_rows: 17,
            pending_category: None,
            player_info: false,
            player: crate::player_info::State::new(&[]).unwrap(),
            saved_panels: false,
            catalog: None,
            owned_rows: Vec::new(),
            my_business: true,
            owned_scroll: 0,
            owned_eligible: [false; 52],
            other_rows: Vec::new(),
            commodity: false,
            other_selected: None,
            other_scroll: 0,
            rows: Vec::new(),
            open: false,
            selected: None,
            scroll: 0,
            pressed: None,
            list_input: ListInput::default(),
            hover: None,
            tutorial_activated: None,
            flash_tick: 0,
            dirty: true,
            prepared: None,
        }
    }
    /// Invented finite report geometry shared by live selection regressions.
    pub fn property_link_fixture(prestige: bool) -> (Assets, Locator, [i32; 2]) {
        let mut assets = Assets::routing_test_fixture();
        assets.bounds = [40., 20., 240., 280.];
        assets.display = [640, 480];
        assets.city_slider_widths = [12; 3];
        let mut state = fresh();
        state.attach_people(report(7));
        state.prestige_mode = prestige;
        state.ownership_mode = !prestige;
        state.prestige = Some(crate::city_prestige::Prestige {
            rows: vec![crate::city_prestige::Row::Block(7)],
            values: [0.; 52],
            overlay_categories: vec![7],
        });
        state.ownership = Some(crate::city_ownership::Ownership {
            badges: [crate::ownership_badges::Badge {
                character: None,
                remaining: 0,
            }; 52],
            groups: vec![vec![7]],
        });
        let row = usize::from(!prestige);
        let line = assets.city_report_layout().list.line(row, false);
        let point = [
            (line[0] + 20.) as i32 * 2,
            ((line[1] + line[3]) * 0.5) as i32 * 2,
        ];
        (assets, state, point)
    }
    pub fn city_scroll_input_fixture() -> (Assets, Locator) {
        let (mut assets, mut state, _) = property_link_fixture(true);
        assets.city_modes.buttons = std::array::from_fn(|i| {
            let left = 50. + i as f32 * 30.;
            [left, 30., left + 20., 45.]
        });
        state.city_visible_rows = assets.city_report_layout().list.visible_rows();
        (assets, state)
    }
    pub fn city_scroll_input_points(assets: &Assets) -> [[f64; 2]; 5] {
        std::array::from_fn(|i| {
            let b = if i < 4 {
                assets.city_modes.buttons[i]
            } else {
                assets.city_report_layout().list.bounds
            };
            [f64::from(b[0] + b[2]), f64::from(b[1] + b[3])]
        })
    }
    pub fn city_scroll_origins(state: &Locator) -> [usize; 2] {
        [state.prestige_scroll, state.ownership_scroll]
    }
    fn report(value: i32) -> crate::city_people::Report {
        crate::city_people::Report {
            initialized: true,
            markers: vec![],
            rows: vec![crate::city_people::Row {
                style: 0,
                label: 1,
                value,
            }],
        }
    }
    #[cfg(test)]
    fn rows(ids: &[u32]) -> Vec<Row> {
        ids.iter()
            .map(|&kind| Row {
                label: kind + 100,
                kind,
            })
            .collect()
    }
    #[test]
    fn two_refreshes_keep_poll_choice_and_new_reports_cancel_input() {
        let mut old = fresh();
        old.attach_people(report(1));
        old.city_info = false;
        old.poll_info = true;
        old.people_mode = 3;
        old.pressed = Some(Action::Toggle);
        old.hover = Some(Action::Poll);
        old.pending_category = Some(8);
        old.tutorial_activated = Some(12);
        for value in [2, 3] {
            let mut new = fresh();
            new.attach_people(report(value));
            new.attach_polls(Some(std::array::from_fn(|_| {
                openmt2001::consumer_poll::Poll {
                    residents: value as u16,
                    ..Default::default()
                }
            })));
            new.retain_ui_choices(&old, 2, 2).unwrap();
            assert_eq!(new.open, old.open);
            assert!(new.poll_info && !new.city_info && !new.player_info);
            assert_eq!(new.people_mode, 3);
            assert_eq!(new.city_people.as_ref().unwrap().rows[0].value, value);
            assert_eq!(new.polls.as_ref().unwrap()[8].residents, value as u16);
            assert!(new.pressed.is_none() && new.hover.is_none() && new.pending_category.is_none());
            assert!(new.tutorial_activated.is_none() && new.prepared.is_none() && new.dirty);
            new.open = false;
            old = new;
        }
    }
    #[test]
    fn press_refresh_release_keeps_enabled_report_controls() {
        let mut old = fresh();
        old.attach_people(report(1));
        old.open = true;
        old.city_info = true;
        old.prestige =
            Some(crate::city_prestige::Prestige::from_categories(&[[0; 380]; 52]).unwrap());
        old.rights = Some(crate::city_rights::Rights {
            categories: [crate::city_rights::Category {
                mode: 0,
                owner: 0,
                remaining: 0,
            }; 52],
            owner_number: 1,
        });
        old.ownership =
            Some(crate::city_ownership::Ownership::from_categories(&[[0; 380]; 52], &[]).unwrap());
        for action in (0..4)
            .map(Action::CityMode)
            .chain([Action::PeopleStep(true), Action::City])
        {
            assert_eq!(old.latch_action(action, true), None);
            let mut new = fresh();
            new.attach_people(report(2));
            new.prestige = old.prestige.clone();
            new.rights = Some(crate::city_rights::Rights {
                categories: old.rights.as_ref().unwrap().categories,
                owner_number: 1,
            });
            new.ownership = old.ownership.clone();
            new.retain_ui_choices(&old, 2, 2).unwrap();
            assert_eq!(new.latch_action(action, false), Some(action));
            assert_eq!(new.latch_action(action, false), None);
        }
    }

    #[test]
    fn city_tabs_activate_through_mouse_dispatch_after_refresh() {
        let assets = super::people_entry_tests::synthetic_assets();
        for mode in 0..4 {
            let mut old = fresh();
            old.attach_people(report(1));
            old.prestige =
                Some(crate::city_prestige::Prestige::from_categories(&[[0; 380]; 52]).unwrap());
            old.rights = Some(crate::city_rights::Rights {
                categories: [crate::city_rights::Category {
                    mode: 0,
                    owner: 0,
                    remaining: 0,
                }; 52],
                owner_number: 1,
            });
            old.ownership = Some(
                crate::city_ownership::Ownership::from_categories(&[[0; 380]; 52], &[]).unwrap(),
            );
            // Exercise reselecting People as well as switching to other tabs.
            old.people_mode = 2;
            let b = assets.city_layout.buttons[mode];
            let point = Some([(b[0] + b[2]) as i32, (b[1] + b[3]) as i32]);
            old.mouse_input(&assets, point, true);
            assert!(!old.prestige_mode && old.people_mode == 2);
            let mut new = fresh();
            new.attach_people(report(2));
            new.prestige = old.prestige.clone();
            new.rights = old.rights.take();
            new.ownership = old.ownership.clone();
            new.retain_refresh_ui_from(&old, [19; 2], &[], &[]).unwrap();
            new.mouse_input(&assets, point, false);
            assert_eq!(
                (new.prestige_mode, new.rights_mode, new.ownership_mode),
                (mode == 1, mode == 2, mode == 3)
            );
            if mode == 0 {
                assert_eq!(new.people_mode, 0);
            }
            assert_eq!(new.take_tutorial_control(), Some(24 + mode as u32));
        }
    }

    #[test]
    fn owned_row_refresh_keeps_unrelated_press_and_cancels_missing_building() {
        let mut state = fresh();
        state.latch_action(Action::CityMode(1), true);
        state.update_owned_rows(vec![OwnedRow {
            label: 7,
            building: Some(2),
        }]);
        assert_eq!(
            state.latch_action(Action::CityMode(1), false),
            Some(Action::CityMode(1))
        );
        state.latch_action(Action::OwnedBusiness(2), true);
        state.update_owned_rows(vec![OwnedRow {
            label: 8,
            building: Some(2),
        }]);
        assert_eq!(
            state.latch_action(Action::OwnedBusiness(2), false),
            Some(Action::OwnedBusiness(2))
        );
        state.latch_action(Action::OwnedBusiness(2), true);
        state.update_owned_rows(vec![]);
        state.update_owned_rows(vec![OwnedRow {
            label: 7,
            building: Some(2),
        }]);
        assert_eq!(state.latch_action(Action::OwnedBusiness(2), false), None);
    }

    #[test]
    fn press_refresh_release_cancels_removed_controls() {
        let mut old = fresh();
        old.attach_people(report(1));
        old.open = true;
        old.city_info = true;
        old.prestige =
            Some(crate::city_prestige::Prestige::from_categories(&[[0; 380]; 52]).unwrap());
        old.latch_action(Action::CityMode(1), true);
        let mut new = fresh();
        new.attach_people(report(2));
        new.retain_ui_choices(&old, 2, 2).unwrap();
        // A disappearing child cannot re-arm itself if it later returns.
        new.prestige = old.prestige.clone();
        assert_eq!(new.latch_action(Action::CityMode(1), false), None);
    }

    #[test]
    fn press_refresh_release_remaps_finance_player_identity() {
        let mut record = [0; 440];
        record[0xc] = 1;
        let mut old = fresh();
        old.open = true;
        old.player_info = true;
        old.player = crate::player_info::State::new(&[record, record]).unwrap();
        for action in [
            Action::PlayerSelect {
                player: 1,
                position: 1,
            },
            Action::PeriodStep(true),
        ] {
            old.latch_action(action, true);
            let mut new = fresh();
            new.player = crate::player_info::State::new(&[record, record]).unwrap();
            new.retain_refresh_ui_from(&old, [19; 2], &[], &[]).unwrap();
            assert_eq!(new.latch_action(action, false), Some(action));
            let mut gone = fresh();
            gone.retain_refresh_ui_from(&old, [19; 2], &[], &[])
                .unwrap();
            assert_eq!(gone.latch_action(action, false), None);
        }
    }

    #[test]
    fn press_refresh_release_remaps_owned_building_and_rejects_replaced_index() {
        use openmt2001::render_scene::InspectionBuilding;
        let building = |slot| InspectionBuilding {
            category: 3,
            ..super::tests::map_building([0; 4], None, slot)
        };
        let mut old = fresh();
        old.open = true;
        old.owned_rows = vec![OwnedRow {
            label: 7,
            building: Some(0),
        }];
        old.latch_action(Action::OwnedBusiness(0), true);
        let mut new = fresh();
        new.owned_rows = vec![OwnedRow {
            label: 7,
            building: Some(1),
        }];
        new.retain_refresh_ui_from(&old, [19; 2], &[building(8)], &[building(9), building(8)])
            .unwrap();
        assert_eq!(
            new.latch_action(Action::OwnedBusiness(1), false),
            Some(Action::OwnedBusiness(1))
        );
        let mut removed = fresh();
        removed.owned_rows = old.owned_rows.clone();
        removed
            .retain_refresh_ui_from(&old, [19; 2], &[building(8)], &[building(9)])
            .unwrap();
        assert_eq!(removed.latch_action(Action::OwnedBusiness(0), false), None);
        let mut reused = building(8);
        reused.category = 4;
        let mut replacement = fresh();
        replacement.owned_rows = old.owned_rows.clone();
        replacement
            .retain_refresh_ui_from(&old, [19; 2], &[building(8)], &[reused])
            .unwrap();
        assert_eq!(
            replacement.latch_action(Action::OwnedBusiness(0), false),
            None
        );
    }

    #[test]
    fn press_refresh_release_keeps_list_keys_and_enabled_scrollbars() {
        for action in [
            Action::Select(7),
            Action::Mode(1),
            Action::Scroll(1),
            Action::ScrollTrack,
        ] {
            let mut old = fresh();
            old.open = true;
            old.my_business = false;
            old.rows = rows(&[6, 7, 8]);
            old.latch_action(action, true);
            let mut new = fresh();
            new.rows = rows(&[7, 8, 9]);
            new.retain_ui_choices(&old, 1, 1).unwrap();
            assert_eq!(new.latch_action(action, false), Some(action));
            old.latch_action(action, true);
            let mut removed = fresh();
            removed.rows = rows(&[9]);
            removed.retain_ui_choices(&old, 2, 2).unwrap();
            if !matches!(action, Action::Mode(_)) {
                assert_eq!(removed.latch_action(action, false), None);
            }
        }
    }

    #[test]
    fn commodity_orientation_and_stable_scroll_remap_then_removal() {
        let mut old = fresh();
        old.commodity = true;
        old.rows = rows(&[5, 6, 7, 8]);
        old.other_rows = rows(&[10, 11, 12]);
        old.selected = Some(6);
        old.other_selected = Some(11);
        old.scroll = 1;
        old.other_scroll = 1;
        let mut new = fresh();
        new.rows = rows(&[11, 12, 13]);
        new.other_rows = rows(&[6, 7, 8]);
        new.retain_ui_choices(&old, 1, 1).unwrap();
        assert!(new.commodity);
        assert_eq!(new.rows, rows(&[6, 7, 8]));
        assert_eq!((new.selected, new.other_selected), (Some(6), Some(11)));
        assert_eq!((new.scroll, new.other_scroll), (0, 0));
        let mut shorter = fresh();
        shorter.rows = rows(&[99]);
        shorter.other_rows = rows(&[1]);
        shorter.retain_ui_choices(&new, 19, 19).unwrap();
        assert_eq!((shorter.selected, shorter.other_selected), (None, None));
        assert_eq!(
            (shorter.scroll, shorter.other_scroll, shorter.owned_scroll),
            (0, 0, 0)
        );
    }
    #[test]
    fn financial_slot_and_period_use_new_records_with_fallback() {
        let mut record = [0u8; 440];
        record[0xc] = 1;
        let mut old = fresh();
        old.player = crate::player_info::State::new(&[record, record, record]).unwrap();
        old.player.players = vec![2, 0, 1];
        old.player.selected = 0;
        old.player.today = false;
        old.player.scroll = 999;
        old.player_info = true;
        let mut changed = record;
        changed[0xa0 - 4 + 152..0xa0 + 152].copy_from_slice(&42f32.to_le_bytes());
        let mut new = fresh();
        new.player = crate::player_info::State::new(&[record, record, changed]).unwrap();
        new.retain_ui_choices(&old, 19, 19).unwrap();
        assert_eq!(new.player.players[new.player.selected], 2);
        assert!(!new.player.today);
        assert_eq!(new.player.records[2], changed);
        assert_eq!(
            new.player.rows,
            crate::player_info::report(&changed, false).unwrap()
        );
        assert!(new.player.rows.iter().any(|r| r.amount == 42f32.to_bits()));
        assert_eq!(
            new.player.scroll,
            openmt2001::frontend_list::rich_scroll_maximum(
                new.player.line_count(),
                new.player.visible_rows
            )
        );
        let mut missing = fresh();
        missing.player = crate::player_info::State::new(&[record, record]).unwrap();
        missing.player.current = Some(1);
        missing.retain_ui_choices(&new, 19, 19).unwrap();
        assert_eq!(missing.player.players[missing.player.selected], 1);
        let mut empty = fresh();
        empty.retain_ui_choices(&missing, 19, 19).unwrap();
        assert!(!empty.player_info && empty.player.rows.is_empty());
        assert_eq!((empty.player.selected, empty.player.scroll), (0, 0));
    }
    #[test]
    fn scene_refresh_resets_displaced_financial_page_before_next_status() {
        let mut records = [[0; 440]; 3];
        for record in &mut records {
            record[0xc] = 1;
        }
        let mut old = fresh();
        old.player = crate::player_info::State::new(&records).unwrap();
        old.player.current = Some(0);
        old.player.selected = 2;
        old.player.today = false;
        old.player_info = true;
        records[1][0xc] = 0;
        let mut new = fresh();
        new.player = crate::player_info::State::new(&records).unwrap();
        new.retain_ui_choices(&old, 19, 19).unwrap();
        assert_eq!(new.player.players[new.player.selected], 0);
        assert!(!new.player.today);
        assert_eq!(
            new.player.rows,
            crate::player_info::report(&records[0], false).unwrap()
        );
        assert_eq!(new.player.scroll, 0);
    }
    #[test]
    fn missing_categories_reset_scroll_and_page_capabilities() {
        use crate::city_prestige::{Prestige, Row as P};
        let prestige = |rows| Prestige {
            rows,
            values: [0.; 52],
            overlay_categories: vec![],
        };
        let mut old = fresh();
        old.city_info = true;
        old.prestige_mode = true;
        old.prestige = Some(prestige((0..25).map(P::Block).collect()));
        old.prestige_scroll = 5;
        let mut new = fresh();
        new.city_people = Some(report(2));
        new.prestige = Some(prestige((5..25).map(P::Block).collect()));
        new.retain_ui_choices(&old, 19, 19).unwrap();
        // 0x4308d0 retains the numeric origin rather than anchoring a category;
        // 0x432600 / 0x4326d0 clamp it to the shortened list's terminal offset.
        assert_eq!(new.prestige_scroll, 4);
        assert!(new.city_info && new.prestige_mode);
        let mut gone = fresh();
        gone.retain_ui_choices(&new, 19, 19).unwrap();
        assert!(!gone.city_info && !gone.prestige_mode);
        assert_eq!(gone.prestige_scroll, 0);
    }
}

#[cfg(test)]
mod ordinary_toolbar_assets_tests {
    use super::*;
    #[test]
    #[ignore = "requires supplied archive/installer/v1.4 language; optional capture feature and OPENMT2001_TOOLBAR_CAPTURE directory"]
    fn closed_strip_keeps_disabled_lease_without_body_title_surfaces() {
        let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let exe = read("OPENMT2001_EXE");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let param = openmt2001::fixtures::path("PARAMETERS");
        let installer = param.parent().unwrap().parent().unwrap();
        let path = openmt2001::fixtures::path("EXE");
        let language = path
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("US/language/usa");
        let bytes = fs::read(language.join("tycoon.bin")).unwrap();
        let offsets = fs::read(language.join("tycoon.off")).unwrap();
        let mut at = 0;
        let strings = offsets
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
        let assets = Assets::load(&index, &archive, installer, &strings, &exe).unwrap();
        let mut q = toolbar_collapse::Policy {
            category: 33,
            shown: true,
            nonzero_kind: true,
            lease_available: false,
            build_allowed: true,
            tutorial_allowed: [true; 3],
        };
        let input = toolbar_collapse::Input::default();
        let state = crate::utility_report::View::default();
        let base = assets.toolbar_closed_base.len();
        let closed = assets.toolbar_surfaces(q, &input, &state, false);
        assert_eq!(
            closed.len(),
            base + 6,
            "all three visible buttons retain backing+icon"
        );
        assert_eq!(
            closed[base + 2].pixels,
            assets.toolbar_disabled.pixels,
            "unavailable lease uses native blocked-image fallback, not omission"
        );
        assert_eq!(
            closed[base + 3].pixels,
            assets.property_side_icons[1].pixels
        );
        let opened = assets.toolbar_surfaces(q, &input, &state, true);
        assert_eq!(
            opened.len(),
            6,
            "open side overlay contains no second body/title/base"
        );
        assert_eq!(opened[0].vertices[0][0], 5.6_f32);
        assert_eq!(assets.property_side_bounds[1][1], 77.6_f32);
        // A tutorial lock (DisableAllControls) keeps the normal look: the open
        // body's Information button keeps its selected backing and the others
        // their normal one, none disabled.
        let mut locked = q;
        locked.lease_available = true;
        locked.tutorial_allowed = [false; 3];
        let opened = assets.toolbar_surfaces(locked, &input, &state, true);
        assert_eq!(opened.len(), 6);
        for (backing, expected) in opened.iter().step_by(2).zip([1, 0, 0]) {
            assert_eq!(backing.pixels, assets.icon_backgrounds[expected].pixels);
            assert_ne!(backing.pixels, assets.toolbar_disabled.pixels);
        }
        q.nonzero_kind = false;
        assert_eq!(
            assets.toolbar_surfaces(q, &input, &state, false).len(),
            base + 2
        );
        q.shown = false;
        assert!(assets.toolbar_surfaces(q, &input, &state, false).is_empty());
        #[cfg(feature = "capture")]
        if let Ok(out) = std::env::var("OPENMT2001_TOOLBAR_CAPTURE") {
            let out = std::path::PathBuf::from(out);
            assert!(out.is_dir());
            let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            if cfg!(windows) {
                descriptor.backends = wgpu::Backends::DX12;
            }
            let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
            q.shown = true;
            q.nonzero_kind = true;
            let panel = assets
                .ordinary_toolbar_scene(&renderer, q, &input, &state, false)
                .unwrap();
            crate::capture_test::capture_standalone(
                &renderer,
                &panel,
                out.join("toolbar-closed-disabled-lease.png")
                    .to_str()
                    .unwrap(),
            );
        }
    }
}

#[cfg(test)]
mod open_facing_fixture {
    use super::*;
    use crate::business_view::facing_fixture::{Inputs, same};
    #[test]
    #[ignore = "SHA-pinned supplied mesh/PE/font/language and default commodity script; actual Assets::load, no city/GPU"]
    fn supplied_locator_open_bases_and_unchanged_closed_toolbar() {
        let f = Inputs::read();
        let index = f.index();
        let strings = f.strings.iter().map(Vec::as_slice).collect::<Vec<_>>();
        // Normal Locator constructor evaluates its existing commodity grouping
        // script. This fixture opens no Session, world, scene or gameplay loop.
        let assets =
            Assets::load(&index, &f.archive, &f.installer, &strings, &f.executable).unwrap();
        assert_eq!(assets.base.len(), 10);
        assert_eq!(assets.property_base.len(), 10);
        let regions = f.open_borders(&assets.base[..9]);
        f.open_borders(&assets.property_base[..9]);
        assert_eq!(assets.bounds, regions[9].bounds);
        let mesh = openmt2001::mesh::CachedMesh::parse(
            f.payload("gamedata2/brand_new_panels/main_panel_v2.tm"),
        )
        .unwrap();
        let image = PeImage::parse(&f.executable).unwrap();
        same(
            &assets.base[9],
            &ui::mpp_background(&mesh, 9, &image).unwrap(),
        );
        same(
            &assets.property_base[9],
            &ui::mpp_background_title(&mesh, 9, &image, Some([0; 4])).unwrap(),
        );
        assert_eq!(assets.property_title_bounds, regions[11].bounds);
        for color in [0xff808080, 0xff10b030] {
            let actual = assets.property_background(color);
            assert_eq!(actual.len(), 12);
            for (a, b) in actual[..10].iter().zip(&assets.property_base) {
                same(a, b);
            }
            let faded = (color & 0x00ff_ffff) | (((color >> 24) / 3) << 24);
            let mut title = Surface::solid();
            title.rect(regions[11].bounds, [color, color, faded, faded]);
            same(&actual[10], &title);
            same(&actual[11], &assets.property_title_icon);
        }
        // Frame0 remains the old complete explicit part list, not frame9's
        // new list. Compare every original vertex/UV/material and strip fill.
        let (mut closed, closed_bounds) = ui::panel_frame_base(
            &index,
            &f.archive,
            "gamedata2/brand_new_panels/main_panel_v2.tm",
            &(0..12).collect::<Vec<_>>(),
            0,
        )
        .unwrap();
        assert_eq!(closed_bounds.len(), 49);
        // Since #146 every panel mesh rejects clockwise faces (UI cull state 3
        // at 0x459237, D3DCULL_CW at 0x4efa5e) and drops parts with no front
        // face; three of frame0's twelve parts are reverse-facing layout quads.
        assert_eq!(closed.len(), 9);
        let closed_regions = openmt2001::ui_mesh::regions(&mesh, 0).unwrap();
        let strip = closed_regions
            .iter()
            .find(|r| r.name == "P_MAIN_VERTCAL_BAR_BACKING")
            .unwrap()
            .bounds;
        let mut fill = Surface::solid();
        fill.rect(strip, [0xff777777, 0x66777777, 0x66777777, 0xff777777]);
        closed.push(fill);
        assert_eq!(assets.toolbar_closed_base.len(), closed.len());
        for (a, b) in assets.toolbar_closed_base.iter().zip(&closed) {
            same(a, b);
        }
        let mut state = crate::utility_report::View::default();
        state.select(Some(33));
        state.open_property_offer(33);
        state.details = true;
        state.scroll = 3;
        let before = (
            state.property_offer_open(),
            state.property_rights_open(),
            state.details,
            state.scroll,
        );
        let q = toolbar_collapse::Policy {
            category: 33,
            shown: true,
            nonzero_kind: true,
            lease_available: false,
            build_allowed: true,
            tutorial_allowed: [true; 3],
        };
        let input = toolbar_collapse::Input::default();
        let collapsed = assets.toolbar_surfaces(q, &input, &state, false);
        assert_eq!(collapsed.len(), closed.len() + 6);
        for (a, b) in collapsed[..closed.len()].iter().zip(&closed) {
            same(a, b);
        }
        let opened = assets.toolbar_surfaces(q, &input, &state, true);
        assert_eq!(
            opened.len(),
            6,
            "open side overlay adds controls only, no second body/title/base"
        );
        for side in 0..3 {
            same(
                &opened[side * 2 + 1],
                &collapsed[closed.len() + side * 2 + 1],
            );
        }
        assert_eq!(
            before,
            (
                state.property_offer_open(),
                state.property_rights_open(),
                state.details,
                state.scroll
            )
        );
        assert!(
            assets
                .toolbar_surfaces(
                    toolbar_collapse::Policy { shown: false, ..q },
                    &input,
                    &state,
                    false
                )
                .is_empty()
        );
        #[cfg(feature = "capture")]
        if let Ok(prefix) = std::env::var("OPENMT2001_FACING_CAPTURE_PREFIX") {
            // Actual loaded base/palette component diagnostics, not full city,
            // report/control/retained Locator choices or native acceptance.
            crate::business_view::facing_fixture::capture(
                &assets.base,
                &format!("{prefix}-locator-open-base.png"),
            );
            crate::business_view::facing_fixture::capture(
                &assets.property_background(0xff10b030),
                &format!("{prefix}-property-open-base.png"),
            );
            crate::business_view::facing_fixture::capture(
                &collapsed,
                &format!("{prefix}-toolbar-closed.png"),
            );
        }
    }
}

#[cfg(test)]
mod main_title_tests {
    use super::*;

    #[test]
    #[ignore = "requires supplied Locator mesh, font3 and string 1136"]
    fn empty_owned_list_draws_original_two_line_message() {
        let f = crate::business_view::facing_fixture::Inputs::read();
        let strings = f.strings.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let assets = Assets::load(
            &f.index(),
            &f.archive,
            &f.installer,
            &strings,
            &f.executable,
        )
        .unwrap();
        let mut state = refresh_ui_tests::fresh();
        state.my_business = true;
        state.owned_rows = vec![OwnedRow {
            label: 1136,
            building: None,
        }];
        let bounds = assets.owned_list();
        let text = &assets.strings[1136];
        let (offsets, wrapped) = openmt2001::prompt_queue::wrap_with_gap(
            &assets.tab,
            text,
            (bounds[2] - bounds[0]).trunc() as i32,
            -1,
        )
        .unwrap();
        let rows = offsets
            .windows(2)
            .map(|r| &wrapped[r[0]..r[1] - 1])
            .collect::<Vec<_>>();
        assert_eq!(
            rows.iter().map(|row| row.len()).collect::<Vec<_>>(),
            [24, 15]
        );
        assert_eq!(&rows.join(&0), text);
        let output = assets.locate_list(&state).unwrap();
        let glyphs = output[3..]
            .iter()
            .map(|page| page.vertices.len() / 6)
            .sum::<usize>();
        assert_eq!(glyphs, rows.iter().map(|row| row.len()).sum::<usize>());
        let mut expected = assets.fonts.clone();
        assert_eq!(
            report_text::paint_message(
                &mut expected,
                &assets.tab,
                &report_text::Layout { bounds },
                text,
                assets.text_palette[0],
            )
            .unwrap(),
            2
        );
        for (actual, expected) in output[3..].iter().zip(expected) {
            assert_eq!(actual.vertices, expected.vertices);
        }
    }

    #[test]
    #[ignore = "requires the supplied archive, installer fonts and v1.4 language"]
    fn city_header_uses_original_resolution_bank() {
        let f = crate::business_view::facing_fixture::Inputs::read();
        let strings = f.strings.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let mut assets = Assets::load(
            &f.index(),
            &f.archive,
            &f.installer,
            &strings,
            &f.executable,
        )
        .unwrap();
        let tabs = assets.city_layout.buttons;
        let property_header = assets.city_layout.header;
        assert!(assets.update_city_header([1024, 768]));
        assert_eq!(assets.city_header[1], 55.6);
        let [l, t, r, b] = assets.offer_button_bounds;
        // The mesh has a fractional origin. Check the stored endpoints;
        // subtracting rounded f32 coordinates need not recover the exact size.
        assert_eq!([r, b], [l + 93., t + 24.]);
        assert_eq!(assets.offer_buttons[2][0].width, 150);
        let city = assets.city_report_layout();
        assert_eq!(city.list.bounds[2], assets.bounds[2] - 15.);
        assert_eq!(city.list.bounds[0], assets.bounds[0]);
        assert_eq!((assets.city_header[1] * 1.6).floor(), 88.);
        assert_eq!(assets.city_header[3] - assets.city_header[1], 14.);
        assert_eq!(
            (assets.tab_strip(4, Some(0), false)[0].vertices[0][1] * 1.6).round(),
            50.
        );
        assert!(!assets.update_city_header([1024, 768]));
        assert_eq!(assets.city_layout.buttons, tabs);
        assert_eq!(assets.city_layout.header, property_header);
        assert!(assets.update_city_header([640, 480]));
        assert_eq!(assets.city_header, property_header);
    }

    #[test]
    fn city_tab_hit_targets_follow_resolution_conversion() {
        let mut state = refresh_ui_tests::fresh();
        state.city_info = true;
        state.open = true;
        for display in [[1280, 960], [3840, 2160]] {
            let size = ui::city_tab_dimensions([[25, 25], [31, 31], [39, 39]], display);
            let layout = ui::mpp_modes([30., 29.6, 190., 300.], size).unwrap();
            let [l, t, r, b] = layout.buttons[0];
            assert_eq!(
                state.city_mode_at(&layout, [(l + r) / 2., (t + b) / 2.]),
                Some(Action::CityMode(0))
            );
            assert_eq!(
                state.city_mode_at(&layout, [l + 1., layout.header[1] + 1.]),
                None
            );
        }
    }

    fn glyph_extent(pages: &[Surface]) -> [f32; 4] {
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
    #[ignore = "requires the supplied archive, installer fonts and v1.4 language"]
    fn panel_titles_are_centred_in_the_green_bar() {
        let f = crate::business_view::facing_fixture::Inputs::read();
        let index = f.index();
        let strings = f.strings.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let assets =
            Assets::load(&index, &f.archive, &f.installer, &strings, &f.executable).unwrap();
        let [left, _, right, _] = assets.city_layout.header;
        let title = |id: usize| {
            let mut fonts = assets.fonts.clone();
            assets.bar_title(&mut fonts, &assets.strings[id]).unwrap();
            glyph_extent(&fonts)
        };
        // Block tabs (28, 1402..1405), utility details (1806..1808), railroad
        // details (1812), City Information (1442..1445) and the business
        // locator modes (1447..1449).
        for id in [
            28, 1402, 1403, 1404, 1405, 1806, 1807, 1808, 1812, 1442, 1443, 1444, 1445, 1447, 1448,
            1449,
        ] {
            let [l, _, r, _] = title(id);
            assert!(l >= left && r <= right, "{id}: {l}..{r}");
            assert!(((l + r) - (left + right)).abs() <= 2., "{id}: {l}..{r}");
        }
        // The original v1.4 at 640x480 draws row 1442 with lit pixels at about
        // x 90..125 and y 62..67, in the same rows as the block title.
        assert_eq!(title(1442), [88.5, 60.5, 129.5, 69.5]);
        // The original v1.4 at 640x480 draws row 28 with lit
        // pixels at x 52..167 and y 62..68 (about 82..270 at 1024x768). Its
        // glyph cells, one pixel wider on each side, cover x 51..168, y 61..69.
        assert_eq!(title(28), [50.5, 60.5, 168.5, 69.5]);
    }

    #[test]
    #[ignore = "requires the supplied archive, installer fonts and v1.4 language"]
    fn landlord_lease_and_rights_pages_use_original_titles() {
        let f = crate::business_view::facing_fixture::Inputs::read();
        let index = f.index();
        let strings = f.strings.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let assets =
            Assets::load(&index, &f.archive, &f.installer, &strings, &f.executable).unwrap();
        // 440540's default row colour is palette0, white.
        assert_eq!(assets.text_palette[0], 0xffffffff);
        let draw = |pages: &[Surface], tab: &[u8], bounds, id: Option<usize>, align| {
            let mut pages = pages.to_vec();
            let money = assets.money(325.).unwrap();
            let text = id.map_or(&money, |id| &assets.strings[id]);
            let rows =
                report_text::paint_title(&mut pages, tab, bounds, text, align, 0xffffffff).unwrap();
            (rows, glyph_extent(&pages))
        };
        let page = report_text::LeasePage::new(assets.bounds);
        let font3 = |bounds, id, align| draw(&assets.fonts, &assets.tab, bounds, id, align);
        // Original v1.4 at 1024x768 (a held lease): the navy bar covers
        // about x 84..266, y 162..180, with $325.00 inside it.
        assert_eq!(
            page.backing.map(|v| v * 1.6),
            [83.840004, 161.6, 266.88608, 180.8]
        );
        let amount = font3(page.amount, None, report_text::Align::Centre);
        assert_eq!(amount, (1, [86.5, 101.5, 132.5, 112.5]));
        // Owner and guide price: large font3 rows at the panel's left.
        assert_eq!(
            font3(page.labels[0].0, Some(54), page.labels[0].1),
            (1, [35.5, 41.5, 122.5, 53.5])
        );
        assert_eq!(page.labels[1].0[1] - page.labels[0].0[1], 12.);
        // The price heading is centred in the panel, directly above the bar.
        let (rows, heading) = font3(page.labels[2].0, Some(57), page.labels[2].1);
        assert_eq!((rows, heading), (1, [75.5, 85.5, 143.5, 97.5]));
        let [l, _, r, _] = assets.bounds;
        assert!(((heading[0] + heading[2]) - (l + r)).abs() <= 1.);
        assert!(heading[3] <= page.backing[1]);
        // The button caption: font2, centred in both directions.
        assert_eq!(
            draw(
                &assets.offer_button_fonts,
                &assets.offer_button_tab,
                assets.offer_button_bounds,
                Some(48),
                report_text::Align::Middle,
            ),
            (1, [75.5, 126.5, 141.5, 136.5])
        );
        // 1202 under ACTIVATE BUILDING RIGHTS: font3 from about y 180 to 309
        // at 1024x768, in the nine lines that real Windows shows, wrapped to
        // the panel.
        assert_eq!(
            font3(
                report_text::rights_message_bounds(assets.bounds),
                Some(1202),
                report_text::Align::Left
            ),
            (9, [36.5, 110.5, 184.5, 194.5])
        );
    }
}

#[cfg(test)]
#[path = "locator/fidelity_tests.rs"]
mod fidelity_tests;

#[cfg(test)]
#[path = "locator/people_entry_tests.rs"]
mod people_entry_tests;

#[cfg(test)]
#[path = "locator/offer_heading_tests.rs"]
mod offer_heading_tests;

fn finance_player_name(
    state: &crate::player_info::State,
    tab: &[u8],
    alphabet: &[u8],
) -> Result<Vec<u8>, String> {
    ui::supported_text(tab, &state.name(alphabet)?)
}

#[test]
fn peer_names_all_bytes_lengths_and_tokens_draw_in_finance_titles() {
    use crate::ui::peer_text_test as peer;
    let tab = ui::synthetic_text_font(5, 8);
    let mut record = [0; 440];
    record[0xc] = 1;
    let mut state = crate::player_info::State::new(&[record]).unwrap();
    for alphabet in [peer::alphabet(), (0..95).collect()] {
        for name in peer::cases() {
            let _ = peer::received_snapshot(&name, 2);
            let field = &mut state.records[0][0x154..];
            field.fill(0);
            let count = name.len().min(field.len());
            field[..count].copy_from_slice(&name[..count]);
            let name = finance_player_name(&state, &tab, &alphabet).unwrap();
            ui::text_widget_style4(
                &mut [Surface::solid(), Surface::solid()],
                &tab,
                &name,
                [0., 0., 200., 40.],
                u32::MAX,
            )
            .unwrap();
        }
    }
}

#[cfg(test)]
#[path = "locator/report_decoration_tests.rs"]
mod report_decoration_tests;

// Inert resources for CPU input routing; never rendered or played.
#[cfg(any(test, feature = "test-support"))]
impl Assets {
    pub fn wheel_test_fixture(finance: bool) -> (Self, Locator, [i32; 2], [i32; 2]) {
        let (mut assets, mut state, _) = refresh_ui_tests::property_link_fixture(true);
        assets.scrollbar = [220., 80., 240., 275.];
        state.open = true;
        state.city_info = !finance;
        state.player_info = finance;
        state.prestige.as_mut().unwrap().rows =
            (0..40).map(crate::city_prestige::Row::Block).collect();
        state.player.rows = vec![
            crate::player_info::Row {
                style: 0,
                label: 0,
                amount: 17f32.to_bits(),
            };
            40
        ];
        let layout = if finance {
            assets.finance_layout()
        } else {
            assets.city_report_layout()
        };
        state.city_visible_rows = layout.list.visible_rows();
        state.player.set_visible_rows(layout.list.visible_rows());
        let center = |[l, t, r, b]: [f32; 4]| [(l + r) as i32, (t + b) as i32];
        let list = center(layout.list.bounds);
        let track = center(ui::slider_track(layout.scrollbar, true));
        (assets, state, list, track)
    }
    /// Invented header-strip bounds for CPU hover tests.
    pub fn with_header_strip_test_bounds(mut self, bounds: [f32; 4]) -> Self {
        self.property_title_action_bounds = bounds;
        self
    }
    pub fn toolbar_admission_test_fixture() -> Self {
        let mut assets = Self::routing_test_fixture();
        assets.property_lease_available.fill(true);
        assets
    }
    pub fn routing_test_fixture() -> Self {
        Self {
            base: Default::default(),
            property_base: Default::default(),
            welcome_body_bounds: std::array::from_fn(|_| Default::default()),
            welcome_version: "1.4".into(),
            property_title_bounds: std::array::from_fn(|_| Default::default()),
            property_title_action_bounds: std::array::from_fn(|_| Default::default()),
            property_title_text_bounds: std::array::from_fn(|_| Default::default()),
            navigator_title_bounds: std::array::from_fn(|_| Default::default()),
            property_title_icon: crate::ui::Surface::solid(),
            citizen_title_icon: crate::ui::Surface::solid(),
            property_title_fonts: Default::default(),
            property_title_tab: Default::default(),
            icon: crate::ui::Surface::solid(),
            player_icon: crate::ui::Surface::solid(),
            city_icon: crate::ui::Surface::solid(),
            poll_icon: crate::ui::Surface::solid(),
            city_tabs: std::array::from_fn(|_| crate::ui::Surface::solid()),
            locator_tabs: std::array::from_fn(|_| crate::ui::Surface::solid()),
            owned_eligible: std::array::from_fn(|_| Default::default()),
            utility_tabs: std::array::from_fn(|_| crate::ui::Surface::solid()),
            property_tabs: std::array::from_fn(|_| crate::ui::Surface::solid()),
            property_side_icons: std::array::from_fn(|_| crate::ui::Surface::solid()),
            property_side_bounds: std::array::from_fn(|_| {
                std::array::from_fn(|_| Default::default())
            }),
            toolbar_closed_base: Default::default(),
            toolbar_transition_frames: Default::default(),
            toolbar_disabled: crate::ui::Surface::solid(),
            offer_buttons: std::array::from_fn(|_| {
                std::array::from_fn(|_| crate::ui::Surface::solid())
            }),
            display: std::array::from_fn(|_| Default::default()),
            offer_arrows: std::array::from_fn(|_| {
                std::array::from_fn(|_| crate::ui::Surface::solid())
            }),
            period_bounds: std::array::from_fn(|_| std::array::from_fn(|_| Default::default())),
            amount_arrow_bounds: std::array::from_fn(|_| {
                std::array::from_fn(|_| Default::default())
            }),
            offer_button_bounds: std::array::from_fn(|_| Default::default()),
            rights_button_bounds: std::array::from_fn(|_| Default::default()),
            rights_fonts: Default::default(),
            rights_tab: Default::default(),
            offer_button_fonts: Default::default(),
            offer_button_tab: Default::default(),
            currency_suffix: Default::default(),
            property_lease_available: std::array::from_fn(|_| Default::default()),
            player_buttons: std::array::from_fn(|_| {
                std::array::from_fn(|_| crate::ui::Surface::solid())
            }),
            city_layout: ui::MppModes {
                buttons: [[0.; 4]; 6],
                icons: [[0.; 4]; 4],
                header: [0.; 4],
            },
            city_header: std::array::from_fn(|_| Default::default()),
            city_tab_sizes: std::array::from_fn(|_| std::array::from_fn(|_| Default::default())),
            city_button_sizes: std::array::from_fn(|_| std::array::from_fn(|_| Default::default())),
            city_modes: ui::MppModes {
                buttons: [[0.; 4]; 6],
                icons: [[0.; 4]; 4],
                header: [0.; 4],
            },
            city_tab_size: std::array::from_fn(|_| Default::default()),
            city_button_size: std::array::from_fn(|_| Default::default()),
            city_slider_widths: std::array::from_fn(|_| Default::default()),
            people_selector: std::array::from_fn(|_| Default::default()),
            tab_backings: std::array::from_fn(|_| crate::ui::Surface::solid()),
            strip_tabs: std::array::from_fn(|_| crate::ui::Surface::solid()),
            main_window: std::array::from_fn(|_| Default::default()),
            prestige_star: crate::ui::Surface::solid(),
            people_dot: crate::ui::Surface::solid(),
            rights_icon: crate::ui::Surface::solid(),
            poll_marker: crate::ui::Surface::solid(),
            people_palette: std::array::from_fn(|_| Default::default()),
            text_palette: std::array::from_fn(|_| Default::default()),
            people_arrows: std::array::from_fn(|_| {
                std::array::from_fn(|_| crate::ui::Surface::solid())
            }),
            ownership_icons: std::array::from_fn(|_| crate::ui::Surface::solid()),
            ownership_fonts: Default::default(),
            ownership_tab: Default::default(),
            ownership_label_widths: std::array::from_fn(|_| Default::default()),
            short_labels: std::array::from_fn(|_| Default::default()),
            ownership_report_labels: std::array::from_fn(|_| Default::default()),
            civic_icons: std::array::from_fn(|_| Default::default()),
            ownership_styles: std::array::from_fn(|_| Default::default()),
            star_size: std::array::from_fn(|_| Default::default()),
            star_bias: Default::default(),
            category_centers: std::array::from_fn(|_| std::array::from_fn(|_| Default::default())),
            icon_backgrounds: std::array::from_fn(|_| crate::ui::Surface::solid()),
            city_icon_backgrounds: std::array::from_fn(|_| crate::ui::Surface::solid()),
            fonts: Default::default(),
            tab: Default::default(),
            strings: Default::default(),
            order: std::array::from_fn(|_| Default::default()),
            citizen_business_labels: std::array::from_fn(|_| Default::default()),
            owner_palette: std::array::from_fn(|_| Default::default()),
            commodity_order: std::array::from_fn(|_| Default::default()),
            memberships: std::array::from_fn(|_| Default::default()),
            block_labels: std::array::from_fn(|_| Default::default()),
            title_labels: std::array::from_fn(|_| Default::default()),
            board_currency: Default::default(),
            bounds: std::array::from_fn(|_| Default::default()),
            report_bounds: std::array::from_fn(|_| std::array::from_fn(|_| Default::default())),
            list: std::array::from_fn(|_| Default::default()),
            scrollbar: std::array::from_fn(|_| Default::default()),
            scrollbar_textures: std::array::from_fn(|_| {
                std::array::from_fn(|_| crate::ui::Surface::solid())
            }),
            period_arrows: std::array::from_fn(|_| {
                std::array::from_fn(|_| std::array::from_fn(|_| crate::ui::Surface::solid()))
            }),
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Locator {
    pub fn caption_input_fixture() -> Self {
        let mut state = refresh_ui_tests::fresh();
        state.saved_panels = true;
        state.attach_people(crate::city_people::Report {
            initialized: true,
            markers: vec![],
            rows: vec![],
        });
        state.attach_polls(Some(std::array::from_fn(|_| Default::default())));
        let mut record = [0u8; 440];
        record[0xc] = 1;
        record[0x154..0x15f].copy_from_slice(b"Test Player");
        state.attach_players(crate::player_info::State::new(&[record]).unwrap());
        state.open = true;
        // attach_people selects the city page; this fixture shows finance instead.
        state.city_info = false;
        state.player_info = true;
        state
    }
    pub fn wheel_test_scroll(&self) -> usize {
        if self.player_info {
            self.player.scroll
        } else {
            self.city_scroll()
        }
    }
}

#[cfg(test)]
mod property_amount_tests {
    use super::*;
    #[test]
    fn property_pointer_keeps_disabled_decrement_capture_through_a_lower_minimum() {
        let mut assets = people_entry_tests::synthetic_assets();
        assets.amount_arrow_bounds = [[40., 80., 56., 96.], [64., 80., 80., 96.]];
        for (i, image) in assets.offer_arrows[0].iter_mut().enumerate() {
            image.pixels = vec![i as u8, 13, 27, 255];
        }
        let report = crate::block_information::Report {
            initialized: true,
            land_rent: vec![vec![]],
            utilities: crate::utility_report::Report {
                groups: Default::default(),
                total: [0.; 4],
                projections: [[0.; 4]; 4],
            },
            utility_categories: [0; 4],
            railroad_categories: [0; 4],
            railroads: None,
            owners: [0; 52],
            leases: [0; 52],
            categories: vec![Some(vec![])],
            names: vec![],
            title_colors: [0; 52],
            businesses: None,
            lease_available: [true; 52],
            build_available: [true; 52],
        };
        let mut state = crate::utility_report::View::default();
        state.open_property_offer(0);
        state.take_property_request();
        state.apply_property_inspection(
            0,
            Ok(openmt2001::session::property::Inspection {
                category: 0,
                owned: false,
                submitted: false,
                panel: openmt2001::property_offer::Panel {
                    visible: 1,
                    amount_visible: 1,
                    action_visible: 1,
                    amount: 47.,
                    minimum: 40.,
                    maximum: 200.,
                    step: 7.,
                    ..Default::default()
                },
            }),
        );
        let lower = Some([96, 176]);
        assets.property_pointer(&mut state, lower, &report, 0);
        assert_eq!(state.property_control_hover, Some(100));
        assert!(state.mouse(true));
        assert_eq!(state.take_property_request().unwrap().panel.amount, 40.);
        assert!(!state.property_control_enabled(100));
        assert!(state.property_control_selected(100));
        // The disabled image wins over the retained pressed image.
        let mut surfaces = Vec::new();
        assets.control_surface(
            &mut surfaces,
            &assets.offer_arrows[0],
            &state,
            100,
            assets.amount_arrow_bounds[0],
            false,
        );
        assert_eq!(surfaces[0].pixels[0], 3);
        assets.property_pointer(&mut state, None, &report, 0);
        for _ in 0..openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS + 2 {
            state.held_update();
        }
        assert_eq!(state.take_property_request().unwrap().panel.amount, 40.);
        // A refreshed range arrives during the same captured hold.
        let mut refreshed = *state.property_panel_state().unwrap();
        refreshed.panel.minimum = 19.;
        state.apply_property_inspection(0, Ok(refreshed));
        assets.property_pointer(&mut state, lower, &report, 0);
        assert_eq!(state.property_control_hover, None, "disabled hit admission");
        for expected in [33., 26., 19.] {
            state.held_update();
            assert_eq!(
                state.take_property_request().unwrap().panel.amount,
                expected
            );
        }
        assert!(state.property_control_selected(100));
        assert!(!state.property_control_enabled(100));
        assert!(state.mouse(false));
        for _ in 0..20 {
            state.held_update();
        }
        assert!(state.take_property_request().is_none());
        assets.property_pointer(&mut state, lower, &report, 0);
        assert!(
            !state.mouse(true),
            "disabled arrow cannot start another hold"
        );
        state.held_update();
        assert!(state.take_property_request().is_none());
        state.mouse(false);
        assets.property_pointer(&mut state, Some([144, 176]), &report, 0);
        assert!(state.mouse(true));
        assert_eq!(state.take_property_request().unwrap().panel.amount, 26.);
        assert!(state.property_control_enabled(100));
        state.mouse(false);
        assets.property_pointer(&mut state, lower, &report, 0);
        assert_eq!(state.property_control_hover, Some(100));
        assert!(state.mouse(true));
        assert_eq!(state.take_property_request().unwrap().panel.amount, 19.);
        state.mouse(false);
    }

    #[test]
    fn disabled_property_decrement_draws_its_disabled_image_until_increment() {
        let mut assets = people_entry_tests::synthetic_assets();
        for (i, image) in assets.offer_arrows[0].iter_mut().enumerate() {
            image.pixels = vec![i as u8, 13, 27, 255];
        }
        let mut state = crate::utility_report::View::default();
        state.open_property_offer(0);
        state.apply_property_inspection(
            0,
            Ok(openmt2001::session::property::Inspection {
                category: 0,
                owned: false,
                submitted: false,
                panel: openmt2001::property_offer::Panel {
                    visible: 1,
                    amount_visible: 1,
                    action_visible: 1,
                    amount: 1100.,
                    ..Default::default()
                },
            }),
        );
        for (control, expected) in [(100, 3), (101, 0)] {
            state.property_control_pointer(Some(control));
            state.mouse(true);
            state.mouse(false);
            let mut surfaces = Vec::new();
            assets.control_surface(
                &mut surfaces,
                &assets.offer_arrows[0],
                &state,
                100,
                [4., 8., 12., 16.],
                false,
            );
            assert_eq!(surfaces[0].pixels[0], expected);
        }
    }
}

#[cfg(test)]
#[path = "locator/finance_city_input_tests.rs"]
mod finance_city_input_tests;

#[cfg(any(test, feature = "test-support"))]
impl Locator {
    pub fn poll_selection_test_value(&self) -> Option<usize> {
        self.poll_category
    }
}
