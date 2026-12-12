//! Original413de0/4141a0 bid controls and415aa0/415bd0 turn timer geometry.
use crate::ui::{self, Surface};
use openmt2001::content_path::ContentPath as _;
use openmt2001::executable::text_fields::TextEntry;
use openmt2001::{
    archive::ArchiveIndex,
    mesh::CachedMesh,
    pe::PeImage,
    render::{PreparedScene, Renderer},
    texture::TextureSet,
};
use std::{fs, path::Path};

#[path = "auction_maps.rs"]
mod maps;

#[path = "auction_projection.rs"]
pub mod projection;
use projection::Projection;

#[cfg(test)]
#[path = "auction_panel/participant_tests.rs"]
mod participant_tests;

/// Participant plates use the bare token column; the title keeps its button portrait.
fn participant_images(
    generic: &TextureSet<'_>,
    art: &openmt2001::game_data::presentation::CharacterArt,
) -> Result<Vec<Surface>, String> {
    art.portraits
        .iter()
        .map(|&texture| {
            generic
                .textures
                .get(texture as usize)
                .map(Surface::from_cached_texture)
                .ok_or_else(|| "Auction participant token index".to_owned())
        })
        .collect()
}

/// 0x414f90 selects top-right name and bottom-right cash in the same rectangle.
/// 0x4406a0 uses the font's line metric; 0x4419f0 emits full glyphs without clipping.
fn participant_text(
    pages: &mut [Surface],
    tab: &[u8],
    text: &[u8],
    bounds: [f32; 4],
    bottom: bool,
    color: u32,
) -> Result<(), String> {
    use openmt2001::{
        font::{Font, Layout},
        gameplay_values::panels::AUCTION_PARTICIPANT_TEXT_INSET,
    };
    let font = Font::parse(tab)?;
    let at = 4 + usize::from(b'W' - b' ') * 44 + 36;
    let height = i32::from_le_bytes(
        tab.get(at..at + 4)
            .ok_or("Auction font line metric")?
            .try_into()
            .unwrap(),
    );
    let inset = AUCTION_PARTICIPANT_TEXT_INSET;
    let width = ui::text_width(tab, text, 1.)? as f32;
    let x = bounds[0].trunc() + (bounds[2] - bounds[0] - width - inset + 0.5).trunc();
    let y = if bottom {
        (bounds[3] - bounds[1] - height as f32).trunc() + (bounds[1] - inset).trunc()
    } else {
        (bounds[1] + inset).trunc()
    };
    for quad in font.layout(
        text,
        Layout {
            origin: [x, y],
            depth: 0.5,
            scale: 1.,
            gap: -1,
            baseline: 0,
        },
    )? {
        pages
            .get_mut(quad.page)
            .ok_or("Auction participant font page")?
            .quad(quad.positions.map(|p| [p[0], p[1]]), quad.uv, [color; 4]);
    }
    Ok(())
}

struct Panel {
    base: Vec<Surface>,
    fill: Surface,
    title: [f32; 4],
    regions: Vec<openmt2001::ui_mesh::Region>,
    backing: [f32; 4],
}
pub use openmt2001::auction_panel::Info;

fn participant_frame(fill: &mut Surface, [l, t, r, b]: [f32; 4], gradient: [u32; 4]) {
    fill.rect([l, t, r, b], gradient);
    // 0x4141a0 outlines both participant frames in opaque RGB (144,144,144).
    for (a, z) in [
        ([l, t], [r, t]),
        ([r, t], [r, b]),
        ([r, b], [l, b]),
        ([l, b], [l, t]),
    ] {
        fill.line(a, z, 0xff909090);
    }
}

#[test]
fn participant_frame_edges_are_opaque_grey_for_every_status_height() {
    for height in [15., 23., 45.] {
        for color in [0x112233, 0x997755] {
            let gradient = [color | 0xff000000, color | 0xff000000, color, color];
            let mut fill = Surface::solid();
            participant_frame(&mut fill, [10., 20., 90., 20. + height], gradient);
            assert_eq!(fill.vertices.len(), 6 + 4 * 6);
            for (vertex, alpha) in fill.vertices[6..].iter().zip(&fill.alpha[6..]) {
                assert_eq!(&vertex[3..6], &[144. / 255.; 3]);
                assert_eq!(*alpha, 255);
            }
            let edges = &fill.vertices[6..];
            for (edge, [x, y]) in edges.as_chunks::<6>().0.iter().zip([
                [10., 19.5],
                [89.5, 20.],
                [10., 19.5 + height],
                [9.5, 20.],
            ]) {
                assert_eq!(&edge[0][..2], &[x, y]);
            }
            assert_eq!(
                &fill.vertices[0][3..6],
                &[16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.)
            );
            assert_eq!(fill.alpha[0], 255);
        }
    }
}

#[test]
#[ignore = "requires original auction panel resources"]
fn original_auction_panel_resources() {
    let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
    let exe = read("OPENMT2001_EXE");
    let archive = read("OPENMT2001_ARCHIVE_BIN");
    let directory = read("OPENMT2001_ARCHIVE_DIR");
    let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let parameters = openmt2001::fixtures::path("PARAMETERS");
    let installer = parameters.parent().unwrap().parent().unwrap();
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
            let end = at + usize::from(u16::from_le_bytes(*n));
            let text = &bytes[at..end];
            at = end;
            text
        })
        .collect::<Vec<_>>();
    let assets = Assets::load(&index, &archive, installer, &strings, &exe).unwrap();
    for (panel, left) in [(&assets.layout, true), (&assets.map, false)] {
        assert_eq!(panel.base.len(), 1, "authored auction border");
        assert!((111. ..113.).contains(&(panel.backing[2] - panel.backing[0])));
        assert!((130. ..132.).contains(&(panel.backing[3] - panel.backing[1])));
        assert!(panel.backing[1] > 340.);
        assert!(if left {
            panel.backing[0] < 10.
        } else {
            panel.backing[0] > 520.
        });
    }
    let hidden_fixture =
        fs::read(openmt2001::fixtures::path("NATIVE_AUCTION_HIDDEN_BUTTON")).unwrap();
    assert_eq!(&hidden_fixture[..8], b"MTAHIT01");
    assert_eq!(hidden_fixture.len(), 8 + 8 + 8 * 4 + 4 * 4);
    let word = |at: usize| u32::from_le_bytes(hidden_fixture[at..at + 4].try_into().unwrap());
    assert_eq!(word(8), 5);
    assert_eq!(word(12), 2);
    let title = assets.bid.title;
    for (i, value) in title.into_iter().enumerate() {
        assert_eq!(value.to_bits(), word(16 + i * 4), "original bid title {i}");
    }
    for (i, value) in assets.hidden_bid_toggle.into_iter().enumerate() {
        assert_eq!(
            value.to_bits(),
            word(32 + i * 4),
            "original hidden hitbox {i}"
        );
    }
    for i in 0..4 {
        assert_eq!(word(48 + i * 4), u32::MAX);
    }
    for bounds in assets.buttons {
        assert!(bounds[2] > bounds[0] && bounds[3] > bounds[1]);
    }
    let auction = openmt2001::auction_panel::Auction {
        visible: true,
        hidden_bid_toggle_enabled: true,
        controls: crate::auction_controls::State {
            buttons_enabled: 31,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut view = View::default();
    for (index, bounds) in assets.buttons.iter().enumerate() {
        let point = [(bounds[0] + bounds[2]) * 0.5, (bounds[1] + bounds[3]) * 0.5];
        assert_eq!(
            view.tutorial_control_at(&assets, Some(point), &auction),
            Some([65, 66, 67, 70, 69][index])
        );
        assert_eq!(view.mouse(&assets, &auction, Some(point), true), None);
        assert!(view.pointer_click_cue(&assets, &auction, Some(point)));
        assert!(!view.pointer_click_cue(&assets, &auction, Some(point)));
        assert!(!view.pointer_click_cue(&assets, &auction, None));
        assert!(!view.pointer_click_cue(&assets, &auction, Some(point)));
        assert!(view.tutorial_control_pressed());
        assert_eq!(
            view.mouse(&assets, &auction, Some(point), false),
            Some(index as u32)
        );
        assert!(!view.pointer_click_cue(&assets, &auction, Some(point)));
        assert!(!view.tutorial_control_pressed());
        view.mouse(&assets, &auction, Some(point), true);
        assert_eq!(view.mouse(&assets, &auction, None, false), None);
        view.mouse(&assets, &auction, Some(point), true);
        view.cancel_press();
        assert_eq!(view.mouse(&assets, &auction, Some(point), false), None);
    }
    let hidden = assets.hidden_bid_toggle;
    let title = assets.bid.title;
    assert_eq!(hidden[0].to_bits(), (title[2] - 16.).to_bits());
    assert_eq!(hidden[1..], title[1..]);
    let point = [(hidden[0] + hidden[2]) * 0.5, (hidden[1] + hidden[3]) * 0.5];
    assert_eq!(
        view.tutorial_control_at(&assets, Some(point), &auction),
        None
    );
    assert_eq!(view.mouse(&assets, &auction, Some(point), true), None);
    assert!(view.pointer_click_cue(&assets, &auction, Some(point)));
    assert_eq!(view.mouse(&assets, &auction, Some(point), false), Some(5));
    let network = openmt2001::auction_panel::Auction {
        hidden_bid_toggle_enabled: false,
        ..auction.clone()
    };
    assert_eq!(view.mouse(&assets, &network, Some(point), true), None);
    assert!(!view.pointer_click_cue(&assets, &network, Some(point)));
    assert_eq!(view.mouse(&assets, &network, Some(point), false), None);
    #[cfg(feature = "capture")]
    if let Ok(path) = std::env::var("OPENMT2001_AUCTION_PANEL_CAPTURE") {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        eprintln!("Auction capture adapter: {}", renderer.adapter_name);
        let state = crate::auction_controls::State {
            ticks: 1,
            price_label: Some(1250),
            buttons_enabled: 31,
            timer_visible: true,
            timer_text: Some(crate::auction_controls::TimerText::Seconds(15)),
            timer: crate::auction_controls::TurnTimer {
                last: 15,
                ..Default::default()
            },
            ..Default::default()
        };
        let board = openmt2001::board::Board::from_v14(&PeImage::parse(&exe).unwrap()).unwrap();
        let info = Info {
            category: 39,
            category_color: board
                .blocks
                .iter()
                .find(|b| b.id == 39)
                .unwrap()
                .pavement_color,
            character: 2,
            actor: b"Pip\0".to_vec(),
            price: 1250,
        };
        let maps = openmt2001::auction_panel::Maps {
            blocks: board
                .blocks
                .iter()
                .filter(|b| b.flags & 1 == 0)
                .map(|b| openmt2001::auction_panel::MapBlock {
                    category: b.id,
                    flags: b.flags,
                    center: b.center,
                    size: b.size,
                    color: b.pavement_color,
                    owner: None,
                })
                .collect(),
            tick: 15,
            ..Default::default()
        };
        let scene =
            crate::auction_scene::Assets::load(&PeImage::parse(&exe).unwrap(), &index, &archive)
                .unwrap()
                .prepare(&renderer, &[0, 2, 8, 9])
                .unwrap();
        // Exercise the live View cache across state changes as well as the
        // original draw path, including the network-suppressed presentation.
        let mut view = View::default();
        for (suffix, enabled, selected) in [
            ("", true, false),
            ("-selected.png", true, true),
            ("-suppressed.png", false, true),
            ("-reset.png", true, false),
        ] {
            let auction = openmt2001::auction_panel::Auction {
                visible: true,
                controls: state.clone(),
                hidden_bid_toggle_enabled: enabled,
                bid_voice_gate: selected,
                info: Some(info.clone()),
                maps: Some(maps.clone()),
                ..Default::default()
            };
            view.prepare(&assets, &renderer, Some(&auction), None)
                .unwrap();
            crate::capture_test::capture_overlay(
                &renderer,
                &scene,
                view.prepared.as_ref().unwrap(),
                &format!("{path}{suffix}"),
            );
        }
        let block = board.blocks.iter().find(|b| b.id == 33).unwrap();
        let property = openmt2001::auction_panel::Auction {
            visible: true,
            controls: state,
            info: Some(Info {
                category: block.id as u32,
                category_color: block.pavement_color,
                ..info
            }),
            maps: Some(openmt2001::auction_panel::Maps {
                buildings: vec![
                    openmt2001::auction_panel::Footprint {
                        grid: [0, 0, 2, 3],
                        character: Some(2),
                        caption: None,
                    },
                    openmt2001::auction_panel::Footprint {
                        grid: [4, 1, 6, 6],
                        character: None,
                        caption: None,
                    },
                ],
                ..maps
            }),
            ..Default::default()
        };
        view.prepare(&assets, &renderer, Some(&property), None)
            .unwrap();
        crate::capture_test::capture_overlay(
            &renderer,
            &scene,
            view.prepared.as_ref().unwrap(),
            &format!("{path}-property.png"),
        );
    }
}
pub struct Assets {
    bid: Panel,
    timer: Panel,
    top: Panel,
    layout: Panel,
    map: Panel,
    map_texture: Surface,
    ownership_texture: Surface,
    background: u32,
    category_titles: Vec<u32>,
    character_colors: Vec<u32>,
    portraits: Vec<Surface>,
    participant_tokens: [Vec<Surface>; 3],
    pub buttons: [[f32; 4]; 5],
    //414040 creates a textureless generic child over the last 16px of the
    // bid-amount title. Its event12 index5 toggles the bidder voice gate.
    hidden_bid_toggle: [f32; 4],
    textures: [[Surface; 3]; 5],
    toggle_indicators: [Surface; 2],
    fonts: [Vec<Surface>; 2],
    tabs: [Vec<u8>; 2],
    label_font: Vec<Surface>,
    label_tab: Vec<u8>,
    text_colors: Vec<u32>,
    strings: Vec<Vec<u8>>,
    timer_labels: [Vec<u8>; 2],
}
#[derive(Default)]
pub struct View {
    pub map_activity:
        std::sync::Arc<std::sync::Mutex<openmt2001::auction_panel::map_hover::Activity>>,
    map_watched: bool,
    map_request: Option<openmt2001::auction_panel::map_hover::Request>,
    map_hover: openmt2001::auction_panel::map_hover::Hover,
    pressed: Option<usize>,
    held: bool,
    cue_latch: Option<usize>,
    key: Option<(openmt2001::auction_panel::Auction, Option<usize>, bool)>,
    pub prepared: Option<PreparedScene>,
    projection: Projection,
    /// The formatted caption of the building last hovered in the block layout.
    building_caption: Option<(openmt2001::auction_panel::BuildingCaption, Vec<u8>)>,
}
impl View {
    /// The text for a hovered building, formatted once while it stays hovered.
    pub fn building_caption_text(
        &mut self,
        caption: &openmt2001::auction_panel::BuildingCaption,
        language: &openmt2001::packed_language::PackedLanguage,
    ) -> Result<&[u8], String> {
        if self
            .building_caption
            .as_ref()
            .is_none_or(|(cached, _)| cached != caption)
        {
            let text = crate::tooltip::world::business_caption(
                caption.proprietor.as_deref(),
                caption.name_text_id,
                language,
            )?;
            self.building_caption = Some((caption.clone(), text));
        }
        Ok(&self.building_caption.as_ref().unwrap().1)
    }
    pub fn forget_building_caption(&mut self) {
        self.building_caption = None;
    }

    pub fn watch_map(
        &mut self,
    ) -> Option<std::sync::Weak<std::sync::Mutex<openmt2001::auction_panel::map_hover::Activity>>>
    {
        if self.map_watched {
            return None;
        }
        self.map_watched = true;
        Some(std::sync::Arc::downgrade(&self.map_activity))
    }

    pub fn set_map_admitted(&self, admitted: bool) {
        if let Ok(mut activity) = self.map_activity.lock() {
            activity.admitted = admitted;
        }
    }
    pub fn map_admitted(&self) -> bool {
        self.map_activity
            .lock()
            .is_ok_and(|activity| activity.admitted)
    }

    pub fn map_hover(&self) -> openmt2001::auction_panel::map_hover::Hover {
        self.map_hover
    }

    pub fn update_map_hover(
        &mut self,
        request: openmt2001::auction_panel::map_hover::Request,
        admitted: bool,
        maps: Option<&openmt2001::auction_panel::Maps>,
    ) -> Result<(), String> {
        let Ok(mut activity) = self.map_activity.lock() else {
            return Ok(());
        };
        activity.admitted = admitted;
        activity.request = Some(request);
        if !admitted {
            return Ok(());
        }
        // Input messages have the same 0x415a80 prelude as message 11.
        // An idle pointer consumes only the worker's two-second sample.
        if self.map_request != Some(request) {
            self.map_hover = openmt2001::auction_panel::map_hover::track(
                request,
                self.map_hover,
                maps.into_iter().flat_map(|m| &m.blocks),
            );
            activity.hover = self.map_hover;
            activity.refresh = None;
            self.map_request = Some(request);
        } else if let Some((sampled_request, hover)) = activity.refresh.take()
            && sampled_request == request
        {
            self.map_hover = hover;
        }
        Ok(())
    }

    pub fn set_camera(&mut self, camera: [f32; 16]) {
        if self.projection.camera != Some(camera) {
            self.projection.camera = Some(camera);
            self.key = None;
        }
    }
    pub fn set_projection(&mut self, projection: Projection) {
        if self.projection != projection {
            self.projection = projection;
            self.key = None;
            self.prepared = None;
        }
    }
    fn hover(
        assets: &Assets,
        pointer: Option<[f32; 2]>,
        auction: &openmt2001::auction_panel::Auction,
    ) -> Option<usize> {
        let [x, y] = pointer?;
        assets
            .buttons
            .iter()
            .enumerate()
            .find_map(|(i, b)| {
                (auction.visible
                    && auction.controls.buttons_enabled & (1 << i) != 0
                    && x >= b[0]
                    && x <= b[2]
                    && y >= b[1]
                    && y <= b[3])
                    .then_some(i)
            })
            .or_else(|| {
                let b = assets.hidden_bid_toggle;
                (auction.visible
                    && auction.hidden_bid_toggle_enabled
                    && x >= b[0]
                    && x <= b[2]
                    && y >= b[1]
                    && y <= b[3])
                    .then_some(5)
            })
    }
    ///413de0 binds50/100/500/PullOut/Pass to globals65/66/67/70/69.
    pub fn tutorial_control_at(
        &self,
        assets: &Assets,
        pointer: Option<[f32; 2]>,
        auction: &openmt2001::auction_panel::Auction,
    ) -> Option<u32> {
        Self::hover(assets, pointer, auction)
            .and_then(|index| [65, 66, 67, 70, 69].get(index).copied())
    }
    pub fn tutorial_control_pressed(&self) -> bool {
        self.pressed.is_some()
    }
    pub fn cancel_press(&mut self) {
        self.pressed = None;
        self.held = false;
        self.cue_latch = None;
    }
    /// 0x443360 phase 3 drops feedback without clearing release arming.
    pub fn suspend_press(&mut self) {
        self.held = false;
        self.cue_latch = None;
    }
    /// 0x43c8e0 and 0x443350 retain the held child until release, including
    /// its visual and sound feedback (0x443080/0x443360).
    pub fn button_feedback(
        &self,
        assets: &Assets,
        auction: &openmt2001::auction_panel::Auction,
        pointer: Option<[f32; 2]>,
    ) -> (Option<usize>, bool) {
        if self.held
            && let Some(captured) = self.pressed
        {
            (Some(captured), true)
        } else {
            (Self::hover(assets, pointer, auction), false)
        }
    }
    /// The captured child's held latch sounds once and stays set off-button.
    pub fn pointer_click_cue(
        &mut self,
        assets: &Assets,
        auction: &openmt2001::auction_panel::Auction,
        pointer: Option<[f32; 2]>,
    ) -> bool {
        if !self.held {
            self.cue_latch = None;
            return false;
        }
        let (hit, _) = self.button_feedback(assets, auction, pointer);
        let cue = hit.is_some() && hit != self.cue_latch;
        self.cue_latch = hit;
        cue
    }
    pub fn mouse(
        &mut self,
        assets: &Assets,
        auction: &openmt2001::auction_panel::Auction,
        pointer: Option<[f32; 2]>,
        down: bool,
    ) -> Option<u32> {
        let hover = Self::hover(assets, pointer, auction);
        if down {
            self.held = true;
            self.pressed = hover;
            None
        } else {
            self.held = false;
            self.cue_latch = None;
            let result = self.pressed.filter(|p| Some(*p) == hover).map(|p| p as u32);
            self.pressed = None;
            result
        }
    }
    pub fn prepare(
        &mut self,
        assets: &Assets,
        renderer: &Renderer,
        auction: Option<&openmt2001::auction_panel::Auction>,
        pointer: Option<[f32; 2]>,
    ) -> Result<(), String> {
        let key = auction.filter(|a| a.visible).map(|a| {
            let (hover, pressed) = self.button_feedback(assets, a, pointer);
            let mut panel = a.clone();
            // The room's per-tick cone pulse does not change the HUD geometry.
            panel.spotlights.clear();
            (panel, hover, pressed)
        });
        if self.key != key {
            self.prepared = key
                .as_ref()
                .map(|(a, h, p)| {
                    assets.prepare_with_info(
                        renderer,
                        &a.controls,
                        *h,
                        *p,
                        a.info.as_ref(),
                        a.maps.as_ref(),
                        &a.participants,
                        toggle_indicator(a.hidden_bid_toggle_enabled, a.bid_voice_gate),
                        self.projection,
                    )
                })
                .transpose()?;
            self.key = key;
        }
        Ok(())
    }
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
        let payload = |name: &str| -> Result<&[u8], String> {
            let e = index
                .find(name)
                .ok_or_else(|| format!("Missing auction panel {name}"))?;
            archive
                .get(e.offset as usize..(e.offset + e.length) as usize)
                .ok_or("Auction panel range".into())
        };
        let palette = image
            .game_data()?
            .get(openmt2001::game_data::panels::TEXT_PALETTE)
            .map_err(|e| e.to_string())?;
        let characters = image
            .game_data()?
            .get(openmt2001::game_data::panels::CHARACTER_STYLES)
            .map_err(|e| e.to_string())?;
        let color = palette.colors[14];
        let panel =
            |name: &str, backing: &str, title: &str, parts: &[usize]| -> Result<Panel, String> {
                let mesh = CachedMesh::parse(payload(name)?)?;
                let regions = openmt2001::ui_mesh::regions(&mesh, 0)?;
                let bounds = |name: &str| {
                    regions
                        .iter()
                        .find(|r| r.name == name)
                        .map(|r| r.bounds)
                        .ok_or_else(|| format!("Missing auction region {name}"))
                };
                let title = bounds(title)?;
                let backing = bounds(backing)?;
                let mut fill = Surface::solid();
                fill.rect(backing, [color; 4]);
                fill.rect(title, [0xff909090, 0xff909090, 0x7f909090, 0x7f909090]);
                //43c3a0 draws the widget mesh before its custom draw callback.
                let base = ui::panel_frame_base(index, archive, name, parts, 0)?.0;
                Ok(Panel {
                    base,
                    fill,
                    title,
                    regions,
                    backing,
                })
            };
        let bid = panel(
            "gamedata2/brand_new_panels/new_auction_bid_v2.tm",
            "AUCTION_BID_BACKING",
            "AUCTION_BID_BID_AMOUNT",
            &[1],
        )?;
        let hidden_bid_toggle = [bid.title[2] - 16., bid.title[1], bid.title[2], bid.title[3]];
        let timer = panel(
            "gamedata2/brand_new_panels/new_auction_timer.tm",
            "AUCTION_TIMER_BACKING",
            "AUCTION_TIMER_TITLE_LABEL",
            &[0],
        )?;
        let top = panel(
            "gamedata2/brand_new_panels/new_auction_top.tm",
            "AUCTION_TOP_BACKING",
            "AUCTION_TOP_SALE_AREA",
            &[0],
        )?;
        let layout = panel(
            "gamedata2/brand_new_panels/new_auction_layout.tm",
            "AUCTION_LAYOUT_BACKING",
            "AUCTION_LAYOUT_TITLE",
            &[1],
        )?;
        let mut map = panel(
            "gamedata2/brand_new_panels/new_auction_map.tm",
            "AUCTION_MAP_BACKING",
            "AUCTION_MAP_TITLE",
            &[1],
        )?;
        // 4159a0 uses half-alpha black for this panel's backing.
        map.fill = Surface::solid();
        map.fill.rect(map.backing, [0x7f000000; 4]);
        map.fill
            .rect(map.title, [0xff909090, 0xff909090, 0x7f909090, 0x7f909090]);
        let navigator = TextureSet::parse(payload("gamedata2/GenericTextures/textures.gtd")?)
            .map_err(|e| e.to_string())?;
        let map_texture = Surface::from_cached_texture(
            navigator
                .textures
                .first()
                .ok_or("Auction navigator base texture missing")?,
        );
        let ownership_texture = Surface::from_cached_texture(
            navigator
                .textures
                .get(13)
                .ok_or("Auction navigator ownership texture missing")?,
        );
        let buttons = [
            "AUCTION_BID50",
            "AUCTION_BID100",
            "AUCTION_BID500",
            "AUCTION_PULLOUT_BUTTON",
            "AUCTION_PASS_BUTTON",
        ]
        .map(|name| {
            bid.regions
                .iter()
                .find(|r| r.name == name)
                .map(|r| r.bounds)
                .ok_or_else(|| format!("Missing auction button {name}"))
        });
        let [a, b, c, d, e] = buttons;
        let generic = TextureSet::parse(payload("gamedata2/GenericTextures640/textures.gtd")?)
            .map_err(|e| e.to_string())?;
        let textures = [128, 131, 134, 85, 82].map(|first| {
            std::array::from_fn(|i| Surface::from_cached_texture(&generic.textures[first + i]))
        });
        let portraits = (0..10)
            .map(|character| {
                let texture = characters.rows[character].auction_portrait;
                generic
                    .textures
                    .get(texture as usize)
                    .map(Surface::from_cached_texture)
                    .ok_or("Auction high bidder portrait index".into())
            })
            .collect::<Result<Vec<_>, String>>()?;
        let art = image
            .game_data()?
            .get(openmt2001::game_data::presentation::CHARACTER_ART)
            .map_err(|e| e.to_string())?;
        let mut participant_tokens = vec![participant_images(&generic, art)?];
        for path in [
            "gamedata2/GenericTextures800/textures.gtd",
            "gamedata2/GenericTextures1024/textures.gtd",
        ] {
            let bank = TextureSet::parse(payload(path)?).map_err(|e| e.to_string())?;
            participant_tokens.push(participant_images(&bank, art)?);
        }
        let font = TextureSet::parse(payload("gamedata2/font640/textures.gtd")?)
            .map_err(|e| e.to_string())?;
        let tabs = ["tahoma12bldnoantip.tab", "tahoma10bldnoantip.tab"].map(|name| {
            fs::read(installer.content_join("Standard/fonts").content_join(name))
                .map_err(|e| e.to_string())
        });
        let [title, body] = tabs;
        let timer_labels = timer_label_glyphs(
            image
                .game_data()?
                .get(openmt2001::game_data::panels::AUCTION_TIMER_LABELS)
                .ok(),
        );
        Ok(Self {
            bid,
            timer,
            top,
            layout,
            map,
            map_texture,
            ownership_texture,
            background: color,
            category_titles: (0..52)
                .map(|i| image.text_id(TextEntry::CategoryLabel(i)))
                .collect::<Result<_, _>>()?,
            character_colors: image
                .game_data()?
                .get(openmt2001::game_data::presentation::OWNER_COLORS)
                .map_err(|e| e.to_string())?
                .primary
                .to_vec(),
            buttons: [a?, b?, c?, d?, e?],
            hidden_bid_toggle,
            textures,
            // 4141a0 selects globals68b274/68b278, entries275/276 in
            // the generic image bank initialized at4c0f9f.
            toggle_indicators: [275, 276]
                .map(|i| Surface::from_cached_texture(&generic.textures[i])),
            portraits,
            participant_tokens: participant_tokens
                .try_into()
                .map_err(|_| "participant token bank count")?,
            fonts: [
                font.textures[2..4]
                    .iter()
                    .map(Surface::from_cached_texture)
                    .collect(),
                font.textures[6..8]
                    .iter()
                    .map(Surface::from_cached_texture)
                    .collect(),
            ],
            tabs: [title?, body?],
            label_font: font.textures[0..2]
                .iter()
                .map(Surface::from_cached_texture)
                .collect(),
            label_tab: fs::read(installer.content_join("Standard/fonts/cust640p.tab"))
                .map_err(|e| e.to_string())?,
            text_colors: palette.colors[..18].to_vec(),
            strings: crate::tooltip::localized_strings(installer, strings)?,
            timer_labels,
        })
    }
    fn text(
        &self,
        surfaces: &mut Vec<Surface>,
        font: usize,
        id: usize,
        bounds: [f32; 4],
        substitution: Option<&[u8]>,
    ) -> Result<(), String> {
        self.text_values(
            surfaces,
            font,
            id,
            bounds,
            &substitution.into_iter().collect::<Vec<_>>(),
        )
    }
    fn text_values(
        &self,
        surfaces: &mut Vec<Surface>,
        font: usize,
        id: usize,
        bounds: [f32; 4],
        substitutions: &[&[u8]],
    ) -> Result<(), String> {
        let mut text = self
            .strings
            .get(id)
            .ok_or("Auction language index")?
            .clone();
        // 0x4e7fe0 does not rescan bytes inserted by an earlier argument.
        let mut start = 0;
        for value in substitutions {
            let at = text[start..]
                .windows(2)
                .position(|s| {
                    s[0] == b'%' - 32 && [b'd' - 32, b's' - 32, b'i' - 32].contains(&s[1])
                })
                .ok_or("Auction language placeholder")?
                + start;
            text.splice(at..at + 2, value.iter().copied());
            start = at + value.len();
        }
        self.text_content(surfaces, font, bounds, &text)
    }
    fn text_content(
        &self,
        surfaces: &mut Vec<Surface>,
        font: usize,
        bounds: [f32; 4],
        text: &[u8],
    ) -> Result<(), String> {
        let mut pages = self.fonts[font].clone();
        // Auction action, timer and sale captions select style 4. Share the
        // measured W line height, glyph advances and integer centering already
        // used by the map headings.
        ui::text_widget_style4(&mut pages, &self.tabs[font], text, bounds, u32::MAX)?;
        surfaces.extend(pages);
        Ok(())
    }
    pub fn prepare(
        &self,
        renderer: &Renderer,
        state: &crate::auction_controls::State,
        hover: Option<usize>,
        pressed: bool,
    ) -> Result<PreparedScene, String> {
        self.prepare_with_info(
            renderer,
            state,
            hover,
            pressed,
            None,
            None,
            &[],
            toggle_indicator(true, false),
            Projection::default(),
        )
    }
    fn participant_surfaces(
        &self,
        surfaces: &mut Vec<Surface>,
        participants: &[crate::auction_labels::Participant],
        projection: Projection,
    ) -> Result<(), String> {
        use openmt2001::gameplay_values::panels::{
            AUCTION_PARTICIPANT_FRAME_ADD, AUCTION_PARTICIPANT_FRAME_SUBTRACT,
        };
        if participants.is_empty() {
            return Ok(());
        }
        let characters = participants.iter().map(|p| p.character).collect::<Vec<_>>();
        let poses = crate::auction_scene::initial_layout(&characters)?;
        let camera = glam::Mat4::from_cols_array(&match projection.camera {
            Some(camera) => camera,
            None => crate::auction_scene::Assets::camera_matrix_for_size(projection.world_size)?,
        });
        let rect = |[x, y, w, h]: [f32; 4]| [x, y, x + w, y + h];
        // 0x4c0e70 selects the interface art bank from the active display.
        let bank = ui::resolution_bank(projection.display).0;
        for (participant, pose) in participants.iter().zip(&poses[7..]) {
            // 414c40 projects the participant anchor one world unit below
            // their seat, using the same camera and aspect as the scene.
            let [x, y, z] = pose.position;
            let clip = camera * glam::Vec4::new(x, y - 1., z, 1.);
            let projected = projection.anchor(clip);
            let bounds = crate::auction_labels::Bounds::from_projected(
                projected,
                [640, 480],
                participant.high_bidder,
                participant.winner,
            );
            let name_cash = rect(bounds.name_cash);
            let status = rect(bounds.status);
            let color = *self
                .character_colors
                .get(participant.character as usize)
                .ok_or("Auction participant character outside palette")?;
            let gradient = [
                color.wrapping_sub(AUCTION_PARTICIPANT_FRAME_SUBTRACT),
                color.wrapping_sub(AUCTION_PARTICIPANT_FRAME_SUBTRACT),
                color.wrapping_add(AUCTION_PARTICIPANT_FRAME_ADD),
                color.wrapping_add(AUCTION_PARTICIPANT_FRAME_ADD),
            ];
            let mut fill = Surface::solid();
            fill.rect(rect(bounds.background), [0x7f000000; 4]);
            for [l, t, r, b] in [name_cash, status] {
                participant_frame(&mut fill, [l, t, r, b], gradient);
            }
            surfaces.push(fill);
            let [l, t, _, b] = name_cash;
            let mut portrait =
                self.participant_tokens[bank][participant.character as usize].clone();
            portrait.quad(
                [[l, t], [l, b], [l + (b - t), b], [l + (b - t), t]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [u32::MAX; 4],
            );
            surfaces.push(portrait);
            let name = participant
                .name
                .iter()
                .map(|&b| {
                    b.checked_sub(32)
                        .filter(|&b| b <= 94)
                        .ok_or("Auction participant name glyph mapping")
                })
                .collect::<Result<Vec<_>, _>>()?;
            let money = |value| {
                ui::integer_money(
                    value,
                    &self.strings[2243],
                    self.strings[2244].first() != Some(&0x4c),
                )
            };
            let mut pages = self.label_font.clone();
            participant_text(
                &mut pages,
                &self.label_tab,
                &name,
                name_cash,
                false,
                self.text_colors[0],
            )?;
            participant_text(
                &mut pages,
                &self.label_tab,
                &money(participant.label.cash),
                name_cash,
                true,
                self.text_colors[participant.label.cash_color as usize],
            )?;
            surfaces.extend(pages);
            let (text, tab, mut pages) = match participant.label.status {
                crate::auction_labels::Text::Empty => continue,
                crate::auction_labels::Text::Language(id) => (
                    self.strings
                        .get(id as usize)
                        .ok_or("Auction participant status language index")?
                        .clone(),
                    &self.label_tab,
                    self.label_font.clone(),
                ),
                crate::auction_labels::Text::Money(value) => {
                    (money(value), &self.tabs[0], self.fonts[0].clone())
                }
            };
            ui::text_widget_style4(&mut pages, tab, &text, status, self.text_colors[0])?;
            surfaces.extend(pages);
        }
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    fn prepare_with_info(
        &self,
        renderer: &Renderer,
        state: &crate::auction_controls::State,
        hover: Option<usize>,
        pressed: bool,
        info: Option<&Info>,
        maps: Option<&openmt2001::auction_panel::Maps>,
        participants: &[crate::auction_labels::Participant],
        toggle: Option<usize>,
        projection: Projection,
    ) -> Result<PreparedScene, String> {
        let surfaces = self.surfaces_with_info(
            state,
            hover,
            pressed,
            info,
            maps,
            participants,
            toggle,
            projection,
        )?;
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
    #[allow(clippy::too_many_arguments)]
    fn surfaces_with_info(
        &self,
        state: &crate::auction_controls::State,
        hover: Option<usize>,
        pressed: bool,
        info: Option<&Info>,
        maps: Option<&openmt2001::auction_panel::Maps>,
        participants: &[crate::auction_labels::Participant],
        toggle: Option<usize>,
        projection: Projection,
    ) -> Result<Vec<Surface>, String> {
        let mut surfaces = self.bid.base.clone();
        surfaces.push(self.bid.fill.clone());
        self.participant_surfaces(&mut surfaces, participants, projection)?;
        self.map_surfaces(&mut surfaces, info, maps)?;
        if let Some(info) = info {
            let bounds = |name| {
                self.top
                    .regions
                    .iter()
                    .find(|r| r.name == name)
                    .map(|r| r.bounds)
                    .ok_or_else(|| format!("Missing auction top region {name}"))
            };
            let character = *self
                .character_colors
                .get(info.character as usize)
                .ok_or("Auction high bidder character outside palette")?;
            let gradient = |rgb: u32| {
                [
                    rgb | 0xff000000,
                    rgb | 0xff000000,
                    (rgb & 0xffffff) | 0x7f000000,
                    (rgb & 0xffffff) | 0x7f000000,
                ]
            };
            let mut fill = Surface::solid();
            fill.rect(self.top.backing, [self.background; 4]);
            fill.rect(self.top.title, gradient(info.category_color));
            fill.rect(bounds("AUCTION_TOP_BID_SHADING")?, gradient(character));
            surfaces.extend(self.top.base.iter().cloned());
            surfaces.push(fill);
            let title = *self
                .category_titles
                .get(info.category as usize)
                .ok_or("Auction title outside registry")?;
            let category = self
                .strings
                .get(title as usize)
                .ok_or("Auction category language index")?;
            self.text_values(&mut surfaces, 0, 1563, self.top.title, &[category])?;
            let amount = ui::integer_money(
                info.price as i32,
                &self.strings[2243],
                self.strings[2244].first() != Some(&0x4c),
            );
            let end = info
                .actor
                .iter()
                .position(|b| *b == 0)
                .ok_or("Unterminated auction high bidder")?;
            let actor = info.actor[..end]
                .iter()
                .map(|b| {
                    b.checked_sub(32)
                        .filter(|b| *b <= 94)
                        .ok_or("Auction actor glyph mapping")
                })
                .collect::<Result<Vec<_>, _>>()?;
            self.text_values(
                &mut surfaces,
                1,
                1564,
                bounds("AUCTION_TOP_BID_INFO_LABEL")?,
                &[&amount, &actor],
            )?;
            let mut portrait = self
                .portraits
                .get(info.character as usize)
                .ok_or("Auction high bidder portrait outside roster")?
                .clone();
            let [l, t, r, b] = bounds("AUCTION_TOP_BID_ICON")?;
            portrait.quad(
                [[l, t], [l, b], [r, b], [r, t]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [u32::MAX; 4],
            );
            surfaces.push(portrait);
        }
        if state.price_label.is_some() {
            //414b17 passes only language1549 to441220; the preceding formatted
            //price buffer is unused in retail1.4.
            self.bid_title(&mut surfaces, 1549)?;
        } else if state.ticks == 0 {
            self.bid_title(&mut surfaces, 1550)?;
        }
        if let Some(image) = toggle {
            // 413e55 configures language1551 in font1, style5, inset20,
            // over the bid title. The indicator uses its final16px strip.
            let mut bounds = self.bid.title;
            bounds[2] -= 20.;
            let mut pages = self.fonts[0].clone();
            ui::text_widget_style5(
                &mut pages,
                &self.tabs[0],
                self.strings
                    .get(1551)
                    .ok_or("Auction toggle language index")?,
                bounds,
                u32::MAX,
            )?;
            surfaces.extend(pages);
            let mut indicator = self.toggle_indicators[image - 275].clone();
            let [l, t, r, b] = self.hidden_bid_toggle;
            indicator.quad(
                [[l, t], [l, b], [r, b], [r, t]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [u32::MAX; 4],
            );
            surfaces.push(indicator);
        }
        for i in 0..5 {
            // 414bb2/414c05 set each child's +0x1c visibility byte.
            // 43e790/43e800 omit hidden children from drawing and hit testing;
            // they have no disabled-but-visible appearance.
            if state.buttons_enabled & (1 << i) == 0 {
                continue;
            }
            let over = hover == Some(i);
            let mut surface =
                self.textures[i][if over { if pressed { 2 } else { 1 } } else { 0 }].clone();
            let [l, t, r, b] = self.buttons[i];
            surface.quad(
                [[l, t], [l, b], [r, b], [r, t]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [u32::MAX; 4],
            );
            surfaces.push(surface);
            if i < 3 {
                let amount = ui::integer_money(
                    openmt2001::gameplay_values::economy::AUCTION_BID_INCREMENTS[i] as i32,
                    &self.strings[2243],
                    self.strings[2244].first() != Some(&0x4c),
                );
                let mut pages = self.fonts[1].clone();
                ui::text_widget_style4(
                    &mut pages,
                    &self.tabs[1],
                    &amount,
                    self.buttons[i],
                    u32::MAX,
                )?;
                surfaces.extend(pages);
            } else {
                self.text(&mut surfaces, 1, [1553, 1554][i - 3], self.buttons[i], None)?;
            }
        }
        if state.timer_visible {
            surfaces.extend(self.timer.base.clone());
            surfaces.push(self.timer.fill.clone());
            self.text(&mut surfaces, 0, 1561, self.timer.title, None)?;
            let body = self
                .timer
                .regions
                .iter()
                .find(|r| r.name == "AUCTION_TIMER_TIMER_AREA")
                .ok_or("Auction timer text area")?
                .bounds;
            match state.timer_text {
                Some(crate::auction_controls::TimerText::Seconds(seconds)) => {
                    let encoded = seconds
                        .to_string()
                        .bytes()
                        .map(|b| b - 32)
                        .collect::<Vec<_>>();
                    self.text(&mut surfaces, 1, 1562, body, Some(&encoded))?;
                }
                Some(crate::auction_controls::TimerText::Label { no_sale }) => {
                    self.text_content(
                        &mut surfaces,
                        1,
                        body,
                        &self.timer_labels[usize::from(no_sale)],
                    )?;
                }
                None => {}
            }
        }
        Ok(surfaces)
    }
}

/// The copy's timer labels, or the engine's, as indices into the label font.
fn timer_label_glyphs(
    supplied: Option<&openmt2001::game_data::panels::AuctionTimerLabels>,
) -> [Vec<u8>; 2] {
    let glyphs = |label: &[u8]| label.iter().map(|b| b - 32).collect::<Vec<_>>();
    match supplied {
        Some(item) => item.labels.each_ref().map(|label| glyphs(label)),
        None => openmt2001::engine_wording::AUCTION_TIMER_LABELS_TEXT.map(glyphs),
    }
}

#[cfg(test)]
mod timer_label_tests {
    #[test]
    fn supplied_labels_win_and_absent_ones_use_the_engines_words() {
        let item = openmt2001::game_data::panels::AuctionTimerLabels {
            labels: [b"Ab".to_vec(), b"Cd".to_vec()],
        };
        assert_eq!(
            super::timer_label_glyphs(Some(&item)),
            [vec![33, 66], vec![35, 68]]
        );
        let own = super::timer_label_glyphs(None);
        for (glyphs, text) in own
            .iter()
            .zip(openmt2001::engine_wording::AUCTION_TIMER_LABELS_TEXT)
        {
            assert!(!glyphs.is_empty());
            assert!(glyphs.iter().map(|g| g + 32).eq(text.iter().copied()));
        }
    }
}

#[cfg(test)]
mod bid_facing_tests {
    use super::*;
    fn area(p: &[[f32; 3]], ids: [usize; 3]) -> f64 {
        let [a, b, c] = ids.map(|i| [f64::from(p[i][0]), -f64::from(p[i][1])]);
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    }
    #[test]
    fn own_pose_oracle_rejects_clockwise_and_degenerate_triangles() {
        let p = [[0., 0., 8.], [0., -2., 8.], [3., -2., 8.], [1.5, -1., 8.]];
        assert_eq!(area(&p, [0, 1, 2]), -6.);
        assert_eq!(area(&p, [0, 2, 1]), 6.);
        assert_eq!(area(&p, [0, 3, 2]), 0.);
        assert_eq!(area(&p, [0, 0, 1]), 0.);
        assert_eq!(area(&p.map(|[x, y, z]| [x, -y, z]), [0, 1, 2]), 6.);
        assert_eq!(
            area(&p.map(|[x, y, _]| [x + 12., y - 4., -9.]), [0, 1, 2]),
            -6.
        );
    }
    fn guard(bytes: &[u8], expected: &str) {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut child = Command::new("sha256sum")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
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
    fn same(a: &Surface, b: &Surface) {
        assert_eq!(a.vertices, b.vertices);
        assert_eq!(a.alpha, b.alpha);
        assert_eq!((a.width, a.height), (b.width, b.height));
        assert_eq!(a.pixels, b.pixels);
        assert!(matches!(
            a.draw().mode,
            openmt2001::render::SurfaceMode::Overlay
        ));
    }
    #[test]
    #[ignore = "SHA-pinned original auction meshes/materials/PE/font/language; CPU fixture, optional capture"]
    fn supplied_panels_cull_reversed_faces_and_preserve_fills_and_regions() {
        let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let exe = read("OPENMT2001_EXE");
        guard(
            &directory,
            "8ecb0d18a3896eba61db9ff6edc10869a84a64229169b52f0f7d981b81980d52",
        );
        guard(
            &exe,
            "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        );
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let payload = |name: &str| {
            let e = index.find(name).unwrap();
            &archive[e.offset as usize..(e.offset + e.length) as usize]
        };
        for (name, hash) in [
            (
                "gamedata2/brand_new_panels/new_auction_bid_v2.tm",
                "350a047ad94909a687878e5b74fdd36bd143d0225bb06f1885b6243c67eafaf2",
            ),
            (
                "gamedata2/brand_new_panels/new_auction_timer.tm",
                "9a44fe1e200310f2333ad816b1d9cfa0bfa660bf3ae570e78089b99e6c16b2db",
            ),
            (
                "gamedata2/brand_new_panels/new_auction_top.tm",
                "eb9783ff1fa45c81d44088afac3b9f0390b59123772bf6d1dafd8160a774b06a",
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
            guard(payload(name), hash);
        }
        let param = openmt2001::fixtures::path("PARAMETERS");
        let installer = param.parent().unwrap().parent().unwrap();
        guard(
            &fs::read(installer.join("Standard/fonts/tahoma12bldnoantip.tab")).unwrap(),
            "03b9924e83bb7a8c650bd58c87bcb3d669dcdf0198bb240e5f964d434d8c62be",
        );
        guard(
            &fs::read(installer.join("Standard/fonts/tahoma10bldnoantip.tab")).unwrap(),
            "7df258462744a70bce18516dd6d79239cd0fd434c7e100ce4ef8ad399d36c644",
        );
        guard(
            &fs::read(installer.join("Standard/fonts/board/usa/tycoon.off")).unwrap(),
            "0cb07d00caba4717e0ae7ee5a757ce9e2a18eb3b3013d5812e9da485a1090f3a",
        );
        guard(
            &fs::read(installer.join("Standard/fonts/board/usa/tycoon.bin")).unwrap(),
            "42696b634f2b7517a645516317341cf40ed2d25efe6931e033f65c527a3d28e1",
        );
        let exe_path = openmt2001::fixtures::path("EXE");
        let language = openmt2001::fixtures::optional("AUCTION_LANGUAGE").unwrap_or_else(|| {
            exe_path
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("US/language/usa")
        });
        let off = fs::read(language.join("tycoon.off")).unwrap();
        let bytes = fs::read(language.join("tycoon.bin")).unwrap();
        guard(
            &off,
            "54a2c8adf44e37138bcaf36bf9c9218e0543880e308a0b9cc9a883ee98265b4d",
        );
        guard(
            &bytes,
            "4d5e302035f3579d2c0cb8cd35a58abae5ea6d8159e6c3661bef091fedff6c38",
        );
        let mut at = 0;
        let strings = off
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
        let assets = Assets::load(&index, &archive, installer, &strings, &exe).unwrap();
        assert_eq!(
            assets.bid.base.len(),
            1,
            "one authored border surface; no part0 backing"
        );
        let image = PeImage::parse(&exe).unwrap();
        let body = u32::from_le_bytes(image.at(0x5362c0, 4).unwrap().try_into().unwrap());
        assert_eq!(assets.background, body);
        for (panel, name, count, backing, title, parts, visible_parts) in [
            (
                &assets.bid,
                "new_auction_bid_v2.tm",
                9,
                "AUCTION_BID_BACKING",
                "AUCTION_BID_BID_AMOUNT",
                &[1][..],
                1,
            ),
            (
                &assets.timer,
                "new_auction_timer.tm",
                4,
                "AUCTION_TIMER_BACKING",
                "AUCTION_TIMER_TITLE_LABEL",
                &[0][..],
                1,
            ),
            (
                &assets.top,
                "new_auction_top.tm",
                7,
                "AUCTION_TOP_BACKING",
                "AUCTION_TOP_SALE_AREA",
                &[0][..],
                0,
            ),
        ] {
            let name = format!("gamedata2/brand_new_panels/{name}");
            let mesh = CachedMesh::parse(payload(&name)).unwrap();
            let pos = mesh.positions(0).unwrap();
            let regions = openmt2001::ui_mesh::regions(&mesh, 0).unwrap();
            assert_eq!(regions.len(), count);
            assert_eq!(panel.regions, regions);
            let (expected_base, bounds) =
                ui::panel_frame_base(&index, &archive, &name, parts, 0).unwrap();
            assert_eq!(panel.base.len(), visible_parts, "{name} visible parts");
            if visible_parts == 0 {
                // The top panel's selected part0 is a reverse-facing layout
                // quad. Its runtime fill and all regions still survive below.
                let ids = mesh.parts[0].vertex_indices().collect::<Vec<_>>();
                assert!(ids.as_chunks::<3>().0.iter().all(|&t| area(&pos, t) > 0.));
            }
            assert_eq!(bounds.len(), count);
            for (a, b) in panel.base.iter().zip(&expected_base) {
                same(a, b);
            }
            for (i, r) in regions.iter().enumerate() {
                let ids = mesh.parts[r.part].vertex_indices().collect::<Vec<_>>();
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
                assert_eq!(r.bounds, expected);
                assert_eq!(bounds[i], expected);
            }
            let bounds = |n| regions.iter().find(|r| r.name == n).unwrap().bounds;
            assert_eq!(panel.backing, bounds(backing));
            assert_eq!(panel.title, bounds(title));
            let mut fill = Surface::solid();
            fill.rect(bounds(backing), [body; 4]);
            fill.rect(
                bounds(title),
                [0xff909090, 0xff909090, 0x7f909090, 0x7f909090],
            );
            same(&panel.fill, &fill);
        }
        let mesh =
            CachedMesh::parse(payload("gamedata2/brand_new_panels/new_auction_bid_v2.tm")).unwrap();
        assert_eq!(
            (mesh.vertex_count, mesh.parts.len(), mesh.frames),
            (60, 9, 10)
        );
        let p = mesh.positions(0).unwrap();
        let ids = mesh.parts[0].vertex_indices().collect::<Vec<_>>();
        assert_eq!(ids.len(), 6);
        assert!(ids.as_chunks::<3>().0.iter().all(|t| area(&p, *t) > 0.));
        let material =
            TextureSet::parse(payload(mesh.texture_names[mesh.parts[0].texture as usize])).unwrap();
        assert!(
            material.textures[0]
                .texels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|&p| p == [146, 144, 144, 255])
        );
        // Original parent submits the complete mesh; only part1 survives
        // its CW cull. Its seven strips are not a bounding-box outline.
        let border = &mesh.parts[1];
        assert_eq!((border.first_vertex, border.last_vertex), (4, 31));
        assert_eq!(mesh.flags & 0x30, 0);
        guard(
            &mesh.vertex_bytes[4 * 12..32 * 12],
            "ab6712831f264b23d8e175a92e925712c7f41e55b3220b7855f4e0e678faf99d",
        );
        let border_ids = border.vertex_indices().collect::<Vec<_>>();
        assert_eq!(border_ids.len(), 42);
        assert_eq!(border_ids.as_chunks::<3>().0.len(), 14);
        assert!(border_ids.as_chunks::<3>().0.iter().all(|t| {
            let a = area(&p, *t);
            a.is_finite() && a < 0.
        }));
        let uv = mesh.uvs();
        let texture =
            TextureSet::parse(payload(mesh.texture_names[border.texture as usize])).unwrap();
        let mut expected_border = Surface::from_cached_texture(&texture.textures[0]);
        for &i in &border_ids {
            expected_border
                .vertices
                .push([p[i][0], -p[i][1], 0.5, 1., 1., 1., uv[i][0], uv[i][1]]);
            expected_border.alpha.push(255);
        }
        let actual = &assets.bid.base[0];
        assert_eq!(actual.vertices.len(), 42);
        same(actual, &expected_border); // Exact original index/UV/material order and vertex alpha.
        // All 42 actual vertices must belong to borderpart1. Since base has
        // exactly this one surface, part0's opaque six-vertex quad is absent.
        assert_ne!(actual.vertices.len(), ids.len());
        for frame in 1..mesh.frames {
            let later = mesh.positions(frame).unwrap();
            for &i in &border_ids {
                assert_eq!(later[i][..2], p[i][..2]);
            }
        }
        let r = &assets.bid.regions;
        assert_eq!(r[0].name, "AUCTION_BID_BACKING");
        for (i, name) in [
            "AUCTION_BID50",
            "AUCTION_BID100",
            "AUCTION_BID500",
            "AUCTION_PULLOUT_BUTTON",
            "AUCTION_PASS_BUTTON",
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(
                assets.buttons[i],
                r.iter().find(|r| r.name == name).unwrap().bounds
            );
        }
        let title = assets.bid.title;
        assert_eq!(
            assets.hidden_bid_toggle,
            [title[2] - 16., title[1], title[2], title[3]]
        );
        // All regions and live control/fill paths survive face rejection;
        // the reverse-facing top layout quad does not become a mesh backing.
        #[cfg(feature = "capture")]
        if let Ok(path) = std::env::var("OPENMT2001_AUCTION_BID_FACING_CAPTURE") {
            let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
            if cfg!(windows) {
                d.backends = wgpu::Backends::DX12;
            }
            let renderer = pollster::block_on(Renderer::new(d)).unwrap();
            let state = crate::auction_controls::State {
                ticks: 1,
                price_label: Some(1250),
                buttons_enabled: 31,
                timer_visible: true,
                timer_text: Some(crate::auction_controls::TimerText::Seconds(15)),
                ..Default::default()
            };
            let info = Info {
                category: 33,
                category_color: 0xff10b030,
                character: 3,
                actor: b"Fixture\0".to_vec(),
                price: 1250,
            };
            let panel = assets
                .prepare_with_info(
                    &renderer,
                    &state,
                    None,
                    false,
                    Some(&info),
                    None,
                    &[],
                    toggle_indicator(true, false),
                    Projection::default(),
                )
                .unwrap();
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
            let underlay = renderer.prepare(&[checker.draw()], view, None).unwrap();
            crate::capture_test::capture_overlay(&renderer, &underlay, &panel, &path);
        }
    }
}

/// 41426c tests the same network flag as414160's input gate. Offline,
/// details858 selects the checked image; reopening starts with the empty box.
fn toggle_indicator(enabled: bool, selected: bool) -> Option<usize> {
    enabled.then_some(if selected { 276 } else { 275 })
}

#[test]
fn toggle_indicator_tracks_live_state_and_network_suppression() {
    assert_eq!(toggle_indicator(true, false), Some(275));
    assert_eq!(toggle_indicator(true, true), Some(276));
    assert_eq!(toggle_indicator(false, false), None);
    assert_eq!(toggle_indicator(false, true), None);
}

#[test]
fn auction_map_renderer_skips_poisoned_observation_without_changing_hover() {
    let mut view = View::default();
    let other = view.map_activity.clone();
    let _ = std::thread::spawn(move || {
        let _guard = other.lock().unwrap();
        panic!("intentional renderer observation poison");
    })
    .join();
    view.set_map_admitted(true);
    assert!(!view.map_admitted());
    let before = view.map_hover();
    view.update_map_hover(
        openmt2001::auction_panel::map_hover::Request {
            bounds: [0., 0., 100., 100.],
            pointer: Some([50, 50]),
            blocked: false,
            modal: false,
            restricted: None,
        },
        true,
        None,
    )
    .unwrap();
    assert_eq!(view.map_hover(), before);
    assert!(view.map_request.is_none());
}

// Inert resources for CPU input routing; never rendered or played.
#[cfg(any(test, feature = "test-support"))]
impl Assets {
    pub fn input_test_fixture() -> Self {
        let mut assets = Self::routing_test_fixture();
        assets.buttons =
            std::array::from_fn(|i| [10. + i as f32 * 30., 20., 30. + i as f32 * 30., 40.]);
        assets.hidden_bid_toggle = [180., 20., 200., 40.];
        assets
    }

    pub fn routing_test_fixture() -> Self {
        Self {
            bid: Panel {
                base: Default::default(),
                fill: crate::ui::Surface::solid(),
                title: std::array::from_fn(|_| Default::default()),
                regions: Default::default(),
                backing: std::array::from_fn(|_| Default::default()),
            },
            timer: Panel {
                base: Default::default(),
                fill: crate::ui::Surface::solid(),
                title: std::array::from_fn(|_| Default::default()),
                regions: Default::default(),
                backing: std::array::from_fn(|_| Default::default()),
            },
            top: Panel {
                base: Default::default(),
                fill: crate::ui::Surface::solid(),
                title: std::array::from_fn(|_| Default::default()),
                regions: Default::default(),
                backing: std::array::from_fn(|_| Default::default()),
            },
            layout: Panel {
                base: Default::default(),
                fill: crate::ui::Surface::solid(),
                title: std::array::from_fn(|_| Default::default()),
                regions: Default::default(),
                backing: std::array::from_fn(|_| Default::default()),
            },
            map: Panel {
                base: Default::default(),
                fill: crate::ui::Surface::solid(),
                title: std::array::from_fn(|_| Default::default()),
                regions: Default::default(),
                backing: std::array::from_fn(|_| Default::default()),
            },
            map_texture: crate::ui::Surface::solid(),
            ownership_texture: crate::ui::Surface::solid(),
            background: Default::default(),
            category_titles: Default::default(),
            character_colors: Default::default(),
            portraits: Default::default(),
            buttons: std::array::from_fn(|_| std::array::from_fn(|_| Default::default())),
            hidden_bid_toggle: std::array::from_fn(|_| Default::default()),
            textures: std::array::from_fn(|_| std::array::from_fn(|_| crate::ui::Surface::solid())),
            toggle_indicators: std::array::from_fn(|_| crate::ui::Surface::solid()),
            fonts: std::array::from_fn(|_| Default::default()),
            tabs: std::array::from_fn(|_| Default::default()),
            label_font: Default::default(),
            label_tab: Default::default(),
            text_colors: Default::default(),
            strings: Default::default(),
            timer_labels: std::array::from_fn(|_| Default::default()),
            participant_tokens: std::array::from_fn(|_| Vec::new()),
        }
    }
}

#[cfg(test)]
mod building_caption_tests {
    use super::*;
    use openmt2001::auction_panel::BuildingCaption;
    use openmt2001::packed_language::PackedLanguage;

    fn language(city_row: &[u8]) -> PackedLanguage {
        let packed = |s: &[u8]| s.iter().map(|b| b - 32).collect::<Vec<_>>();
        let mut rows = vec![vec![]; 1200];
        rows[0] = (0..224).map(|n| n as u8).collect();
        rows[8] = packed(b"%i / %i");
        rows[9] = packed(b"%s - %i");
        rows[100] = packed(b"Kite stall");
        rows[1116] = packed(city_row);
        PackedLanguage::test_rows(rows)
    }

    #[test]
    fn hovered_building_text_is_formatted_once_per_building_until_forgotten() {
        let decode = |bytes: &[u8]| bytes.iter().map(|b| b + 32).collect::<Vec<_>>();
        let mut view = View::default();
        let owned = BuildingCaption {
            proprietor: Some(b"Ivy Marlow".to_vec()),
            name_text_id: 100,
        };
        let city = BuildingCaption {
            proprietor: None,
            name_text_id: 100,
        };
        let first = language(b"The Guild");
        let text = view.building_caption_text(&owned, &first).unwrap();
        assert_eq!(decode(text), b"Ivy Marlow - Kite stall");
        // The same building reuses its text even if the rows were replaced.
        let second = language(b"The Guild Two");
        let text = view.building_caption_text(&owned, &second).unwrap();
        assert_eq!(decode(text), b"Ivy Marlow - Kite stall");
        // Another building is formatted afresh, and so is one after the
        // pointer left the plan.
        let text = view.building_caption_text(&city, &second).unwrap();
        assert_eq!(decode(text), b"The Guild Two / Kite stall");
        view.forget_building_caption();
        let text = view.building_caption_text(&city, &first).unwrap();
        assert_eq!(decode(text), b"The Guild / Kite stall");
    }
}
