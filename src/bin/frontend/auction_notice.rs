//! Original auction announcement41d3d0/41d700/41d870, using its two mesh frames.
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

pub use openmt2001::auction_notice::Notice;

/// Retained announcement panel state. Native41d700 always opens frame1
/// (compact); message12 toggles its mode, while message4 selects the category.
#[derive(Default)]
pub struct State {
    notice: Option<Notice>,
    expanded: bool,
    pressed: bool,
    over_button: bool,
    dirty: bool,
    pub prepared: Option<PreparedScene>,
}
impl State {
    pub fn visible(&self) -> bool {
        self.notice.is_some()
    }

    /// The compact or expanded strip's open/close button (the gavel icon).
    pub fn over_button(&self, assets: &Assets, pointer: Option<[f32; 2]>) -> bool {
        self.notice.is_some() && inside(assets.button_bounds(self.expanded), pointer)
    }
    /// Anywhere on the strip: its backing, which owns the pointer so the
    /// city under it is neither picked nor captioned.
    pub fn covers(&self, assets: &Assets, pointer: Option<[f32; 2]>) -> bool {
        self.notice.is_some()
            && (inside(assets.bounds(self.expanded), pointer)
                || inside(assets.button_bounds(self.expanded), pointer))
    }
    /// Whether the strip shows its expanded body.
    pub fn expanded(&self) -> bool {
        self.expanded
    }

    pub fn click_target(&self, assets: &Assets, pointer: Option<[f32; 2]>) -> bool {
        self.notice.is_some()
            && pointer.is_some_and(|[x, y]| {
                let [l, t, r, b] = assets.button_bounds(self.expanded);
                x >= l && x <= r && y >= t && y <= b
            })
    }
    pub fn update(&mut self, notice: Option<Notice>) {
        if self.notice != notice {
            if self.notice.is_none() || notice.is_none() {
                self.expanded = false;
                self.pressed = false;
            }
            self.notice = notice;
            self.dirty = true;
        }
    }
    /// Return whether the panel consumed input and an optional category view.
    pub fn mouse(
        &mut self,
        assets: &Assets,
        pointer: Option<[f32; 2]>,
        down: bool,
    ) -> (bool, Option<u32>) {
        let Some(notice) = &self.notice else {
            return (false, None);
        };
        let hit = |bounds: [f32; 4]| {
            pointer.is_some_and(|[x, y]| {
                x >= bounds[0] && x <= bounds[2] && y >= bounds[1] && y <= bounds[3]
            })
        };
        let button = hit(assets.button_bounds(self.expanded));
        if self.pressed || button {
            if down {
                self.pressed = button;
            } else {
                if self.pressed && button {
                    self.expanded = !self.expanded;
                }
                self.pressed = false;
            }
            self.over_button = button;
            self.dirty = true;
            return (true, None);
        }
        let backing = hit(assets.bounds(self.expanded));
        (backing, (backing && down).then_some(notice.category))
    }
    pub fn prepare(
        &mut self,
        assets: &Assets,
        renderer: &Renderer,
        pointer: Option<[f32; 2]>,
    ) -> Result<(), String> {
        let bounds = assets.button_bounds(self.expanded);
        let over = pointer.is_some_and(|[x, y]| {
            x >= bounds[0] && x <= bounds[2] && y >= bounds[1] && y <= bounds[3]
        });
        if self.pressed && self.over_button != over {
            self.dirty = true;
        }
        self.over_button = over;
        if self.dirty {
            self.prepared = self
                .notice
                .as_ref()
                .map(|notice| {
                    assets.prepare_state(renderer, notice, self.expanded, self.pressed && over)
                })
                .transpose()?;
            self.dirty = false;
        }
        Ok(())
    }
}
fn inside(bounds: [f32; 4], pointer: Option<[f32; 2]>) -> bool {
    pointer
        .is_some_and(|[x, y]| x >= bounds[0] && x <= bounds[2] && y >= bounds[1] && y <= bounds[3])
}
struct Layout {
    base: Vec<Surface>,
    backing: [f32; 4],
    title: [f32; 4],
    button: [f32; 4],
    timer: [f32; 4],
    portrait: [f32; 4],
    label: [f32; 4],
    bid: [f32; 4],
}
pub struct Assets {
    layouts: Vec<Layout>,
    portraits: Vec<Surface>,
    buttons: [Surface; 2],
    fonts: [Vec<Surface>; 2],
    tabs: [Vec<u8>; 2],
    strings: Vec<Vec<u8>>,
    category_titles: [u32; 52],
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
            let entry = index
                .find(name)
                .ok_or_else(|| format!("Missing auction asset {name}"))?;
            archive
                .get(entry.offset as usize..(entry.offset + entry.length) as usize)
                .ok_or("Auction asset range".into())
        };
        let name = "gamedata2/brand_new_panels/new_auction_external_timer3.tm";
        let mesh = CachedMesh::parse(payload(name)?)?;
        if mesh.frames != 2 {
            return Err("Auction announcement needs its two original frames".into());
        }
        let color = image
            .game_data()?
            .get(openmt2001::game_data::front_end::PANEL_COLORS)
            .map_err(|error| error.to_string())?
            .body();
        let characters = image
            .game_data()?
            .get(openmt2001::game_data::front_end::CHARACTER_RECORDS)
            .map_err(|error| error.to_string())?;
        let mut layouts = Vec::new();
        for frame in 0..2 {
            let regions = openmt2001::ui_mesh::regions(&mesh, frame)?;
            let region = |name: &str| -> Result<[f32; 4], String> {
                regions
                    .iter()
                    .find(|r| r.name == name)
                    .map(|r| r.bounds)
                    .ok_or_else(|| format!("Missing auction region {name}"))
            };
            let backing = region("AUCTION_TIMER_BACKING")?;
            let title = region("AUCTION_TIMER_TITLE_LABEL")?;
            let button = region("AUCTION_TIMER_OPEN_BUTTON")?;
            let mut fill = Surface::solid();
            fill.rect(backing, [color; 4]);
            if frame == 1 {
                fill.rect(title, [0xff909090, 0xff909090, 0x7f909090, 0x7f909090]);
            }
            //43c3a0 draws the mesh before41d870 fills its named regions.
            let mut base = ui::panel_frame_base(index, archive, name, &[0], frame)?.0;
            base.push(fill);
            layouts.push(Layout {
                base,
                backing,
                title,
                button,
                timer: region("AUCTION_TIMER_MINI_TIMER")?,
                portrait: region("AUCTION_TIMER_MINI_BIDDER")?,
                label: region("AUCTION_TIMER_MINI_TIMER_LABEL")?,
                bid: region("AUCTION_TIMER_MINI_BID_LABEL")?,
            });
        }
        let generic = TextureSet::parse(payload("gamedata2/GenericTextures640/textures.gtd")?)
            .map_err(|e| e.to_string())?;
        let mut portraits = Vec::new();
        for character in &characters.rows {
            let texture = character.token;
            portraits.push(Surface::from_cached_texture(
                generic
                    .textures
                    .get(texture as usize)
                    .ok_or("Auction portrait index")?,
            ));
        }
        let font = TextureSet::parse(payload("gamedata2/font640/textures.gtd")?)
            .map_err(|e| e.to_string())?;
        let mut category_titles = [0; 52];
        for (i, title) in category_titles.iter_mut().enumerate() {
            *title = image
                .text_id(TextEntry::CategoryLabel(i as u32))?
                .wrapping_add(1);
        }
        Ok(Self {
            layouts,
            portraits,
            buttons: [278, 280].map(|index| Surface::from_cached_texture(&generic.textures[index])),
            fonts: [
                font.textures[..2]
                    .iter()
                    .map(Surface::from_cached_texture)
                    .collect(),
                font.textures[6..8]
                    .iter()
                    .map(Surface::from_cached_texture)
                    .collect(),
            ],
            tabs: [
                fs::read(installer.content_join("Standard/fonts/cust640p.tab"))
                    .map_err(|e| e.to_string())?,
                fs::read(installer.content_join("Standard/fonts/tahoma10bldnoantip.tab"))
                    .map_err(|e| e.to_string())?,
            ],
            strings: crate::tooltip::localized_strings(installer, strings)?,
            category_titles,
        })
    }
    pub fn bounds(&self, expanded: bool) -> [f32; 4] {
        self.layouts[usize::from(expanded)].backing
    }
    pub fn button_bounds(&self, expanded: bool) -> [f32; 4] {
        self.layouts[usize::from(expanded)].button
    }
    pub fn prepare(
        &self,
        renderer: &Renderer,
        notice: &Notice,
        expanded: bool,
    ) -> Result<PreparedScene, String> {
        self.prepare_state(renderer, notice, expanded, false)
    }
    fn prepare_state(
        &self,
        renderer: &Renderer,
        notice: &Notice,
        expanded: bool,
        pressed: bool,
    ) -> Result<PreparedScene, String> {
        let layout = &self.layouts[usize::from(expanded)];
        let mut surfaces = layout.base.clone();
        let mut portrait = self
            .portraits
            .get(notice.character as usize)
            .ok_or("Auction character outside registry")?
            .clone();
        rect(&mut portrait, layout.portrait);
        surfaces.push(portrait);
        let mut button = self.buttons[usize::from(pressed)].clone();
        rect(&mut button, layout.button);
        surfaces.push(button);
        if let Some(seconds) = notice.seconds {
            self.text(
                &mut surfaces,
                1,
                &ascii(&seconds.to_string())?,
                layout.timer,
                true,
                10.,
            )?;
        }
        if expanded {
            let title = *self
                .category_titles
                .get(notice.category as usize)
                .ok_or("Auction category outside registry")?;
            let mut bounds = layout.title;
            let half = (layout.button[2] - layout.button[0]) * 0.5;
            bounds[0] -= half;
            bounds[2] -= half;
            self.text(&mut surfaces, 1, self.language(title)?, bounds, true, 10.)?;
            self.text(
                &mut surfaces,
                1,
                self.language(1135)?,
                layout.label,
                true,
                10.,
            )?;
            let text = self.bid_text(notice)?;
            self.text(&mut surfaces, 0, &text, layout.bid, false, 8.)?;
        }
        let draws = surfaces.iter().map(Surface::draw).collect::<Vec<_>>();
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
        )
    }
    fn bid_text(&self, notice: &Notice) -> Result<Vec<u8>, String> {
        let end = notice
            .actor
            .iter()
            .position(|b| *b == 0)
            .unwrap_or(notice.actor.len());
        // 41d700 substitutes the stored bytes through 4e7fe0 -> 4e7690.
        let actor =
            openmt2001::prompt_format::map_text_lossy(&notice.actor[..end], self.language(0)?);
        let value = notice.amount as i32;
        let amount = ui::integer_money(
            value,
            self.language(2243)?,
            self.language(2244)?.first() != Some(&0x4c),
        );
        // 0x4e7fe0 scans the template once; an inserted name stays literal.
        let output = openmt2001::prompt_format::resource(
            self.language(1567)?,
            &self.strings,
            &[
                openmt2001::prompt_format::Argument::Glyphs(&actor),
                openmt2001::prompt_format::Argument::Glyphs(&amount),
            ],
        );
        if !output.complete {
            return Err("Auction bid substitution missing".into());
        }
        Ok(output.glyphs)
    }
    fn language(&self, id: u32) -> Result<&[u8], String> {
        self.strings
            .get(id as usize)
            .map(Vec::as_slice)
            .ok_or("Auction language index".into())
    }
    fn text(
        &self,
        surfaces: &mut Vec<Surface>,
        font: usize,
        text: &[u8],
        bounds: [f32; 4],
        center: bool,
        height: f32,
    ) -> Result<(), String> {
        let text = ui::supported_text(&self.tabs[font], text)?;
        let (offsets, copy) = openmt2001::prompt_queue::wrap_with_language(
            &self.tabs[font],
            &text,
            (bounds[2] - bounds[0]).trunc() as i32,
            0,
            self.language(0)?,
        )?;
        let top = (bounds[1] + (bounds[3] - bounds[1] - (offsets.len() - 1) as f32 * height) * 0.5)
            .trunc();
        let mut pages = self.fonts[font].clone();
        for (i, pair) in offsets.windows(2).enumerate() {
            let end = (pair[1] - 1).min(copy.len());
            ui::text(
                &mut pages,
                &self.tabs[font],
                &copy[pair[0].min(end)..end],
                [bounds[0], top + i as f32 * height, bounds[2], bounds[3]],
                center,
                0xffffffff,
            )?;
        }
        surfaces.extend(pages);
        Ok(())
    }
}
fn ascii(s: &str) -> Result<Vec<u8>, String> {
    s.bytes()
        .map(|b| {
            if (32..=126).contains(&b) {
                Ok(b - 32)
            } else {
                Err("Auction text needs an unrecovered glyph mapping".into())
            }
        })
        .collect()
}
fn rect(s: &mut Surface, b: [f32; 4]) {
    s.quad(
        [[b[0], b[1]], [b[0], b[3]], [b[2], b[3]], [b[2], b[1]]],
        [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
        [0xffffffff; 4],
    );
}

#[cfg(any(test, feature = "test-support"))]
pub fn verify_panel(scene: &openmt2001::render_scene::Scene, player: &[u8; 440]) {
    let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
    let exe = read("OPENMT2001_EXE");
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
    let assets = Assets::load(&index, &archive, installer, &strings, &exe).unwrap();
    let notice = Notice {
        category: 33,
        character: u32::from_le_bytes(player[0x14c..0x150].try_into().unwrap()),
        actor: player[0x154..0x1b4].try_into().unwrap(),
        amount: 12500,
        seconds: Some(120),
    };
    assert!(assets.bounds(true)[0] < assets.bounds(false)[0]);
    assert_eq!(assets.button_bounds(true), assets.button_bounds(false));
    #[cfg(feature = "capture")]
    if let Ok(path) = std::env::var("OPENMT2001_AUCTION_NOTICE_CAPTURE") {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        for expanded in [false, true] {
            let panel = assets.prepare(&renderer, &notice, expanded).unwrap();
            crate::capture_test::capture(
                &renderer,
                Some(&panel),
                scene,
                &format!(
                    "{path}-{}.png",
                    if expanded { "expanded" } else { "compact" }
                ),
            );
        }
    }
    let _ = (scene, notice);
}

#[test]
fn announcement_names_follow_selected_language() {
    let mut strings = vec![vec![]; 2245];
    strings[0] = (0..224).map(|n| n as u8).collect();
    strings[0][0xe9 - 32] = 137;
    strings[1567] = ascii("%s bid %s.").unwrap();
    strings[2243] = ascii("$").unwrap();
    strings[2244] = vec![b'L'];
    let mut assets = Assets {
        layouts: vec![],
        portraits: vec![],
        buttons: [Surface::solid(), Surface::solid()],
        fonts: [vec![], vec![]],
        tabs: [vec![], vec![]],
        strings,
        category_titles: [0; 52],
    };
    for (name, glyphs) in [
        (
            b"Andr\xe9".as_slice(),
            [ascii("Andr").unwrap(), vec![137]].concat(),
        ),
        (b"Pip".as_slice(), ascii("Pip").unwrap()),
        (b"A%s%i<B<N".as_slice(), ascii("A%s%i<B<N").unwrap()),
    ] {
        let mut actor = [0; 96];
        actor[..name.len()].copy_from_slice(name);
        actor[name.len() + 1] = b'X';
        let notice = Notice {
            category: 0,
            character: 0,
            actor,
            amount: 12500,
            seconds: Some(120),
        };
        for (placement, suffix) in [(b'L', " bid $12500."), (b'R', " bid 12500$.")] {
            assets.strings[2244] = vec![placement];
            assert_eq!(
                assets.bid_text(&notice).unwrap(),
                [glyphs.clone(), ascii(suffix).unwrap()].concat()
            );
            assert_eq!(notice.actor, actor);
        }
    }
    assets.strings[0][0xe9 - 32] = 149;
    let mut actor = [0; 96];
    actor[..5].copy_from_slice(b"Andr\xe9");
    let notice = Notice {
        category: 0,
        character: 0,
        actor,
        amount: 0,
        seconds: None,
    };
    assert_eq!(assets.bid_text(&notice).unwrap()[4], 149);
}

#[cfg(test)]
mod press_click_tests {
    use super::*;
    #[test]
    fn city_press_click_announcement_only_when_visible_and_over_arrow() {
        let layout = |button| Layout {
            base: vec![],
            backing: [0., 0., 100., 100.],
            title: [0.; 4],
            button,
            timer: [0.; 4],
            portrait: [0.; 4],
            label: [0.; 4],
            bid: [0.; 4],
        };
        let assets = Assets {
            layouts: vec![layout([10., 10., 20., 20.]), layout([30., 10., 40., 20.])],
            portraits: vec![],
            buttons: std::array::from_fn(|_| Surface::solid()),
            fonts: Default::default(),
            tabs: Default::default(),
            strings: vec![],
            category_titles: [0; 52],
        };
        let mut state = State::default();
        assert!(!state.click_target(&assets, Some([15., 15.])));
        state.update(Some(Notice {
            category: 3,
            character: 0,
            actor: [0; 96],
            amount: 0,
            seconds: None,
        }));
        assert!(state.click_target(&assets, Some([15., 15.])));
        assert!(!state.click_target(&assets, Some([10., 50.])));
        state.mouse(&assets, Some([15., 15.]), true);
        assert!(!state.expanded);
        state.mouse(&assets, Some([15., 15.]), false);
        assert!(state.expanded);
        assert!(state.click_target(&assets, Some([35., 15.])));
        assert!(!state.click_target(&assets, Some([15., 15.])));
        state.update(None);
        assert!(!state.click_target(&assets, Some([15., 15.])));
    }
}

#[test]
fn peer_names_all_bytes_lengths_and_format_tokens_stay_literal_in_auction_notices() {
    use crate::ui::peer_text_test as peer;
    let mut strings = vec![vec![]; 2245];
    strings[0] = peer::alphabet();
    strings[1567] = ascii("%s bid %s.").unwrap();
    strings[2243] = ascii("$").unwrap();
    strings[2244] = vec![b'L'];
    let mut assets = Assets {
        layouts: vec![],
        portraits: vec![],
        buttons: [Surface::solid(), Surface::solid()],
        fonts: [vec![Surface::solid(); 2], vec![Surface::solid(); 2]],
        tabs: [ui::synthetic_text_font(5, 8), ui::synthetic_text_font(5, 8)],
        strings,
        category_titles: [0; 52],
    };
    for map in [peer::alphabet(), (0..95).collect()] {
        assets.strings[0] = map;
        for name in peer::cases() {
            let _ = peer::received_snapshot(&name, 2);
            let mut actor = [0; 96];
            let count = name.len().min(actor.len());
            actor[..count].copy_from_slice(&name[..count]);
            let notice = Notice {
                category: 0,
                character: 0,
                actor,
                amount: 12500,
                seconds: None,
            };
            let text = assets.bid_text(&notice).unwrap();
            assert_eq!(
                text,
                [
                    openmt2001::prompt_format::map_text_lossy(&actor, &assets.strings[0]),
                    ascii(" bid $12500.").unwrap()
                ]
                .concat()
            );
            assets
                .text(&mut vec![], 0, &text, [0., 0., 300., 80.], false, 8.)
                .unwrap();
        }
    }
}

// Inert resources for CPU input routing; never rendered or played.
#[cfg(any(test, feature = "test-support"))]
impl Assets {
    /// Invented strip geometry (compact and expanded) for CPU hover tests.
    pub fn hover_test_fixture() -> Self {
        let layout = |backing: [f32; 4]| Layout {
            base: vec![],
            backing,
            title: [0.; 4],
            button: [575., 112., 605., 142.],
            timer: [565., 145., 615., 170.],
            portrait: [570., 175., 610., 205.],
            label: [0.; 4],
            bid: [0.; 4],
        };
        Self {
            layouts: vec![
                layout([560., 110., 620., 210.]),
                layout([440., 110., 620., 210.]),
            ],
            ..Self::routing_test_fixture()
        }
    }
    pub fn routing_test_fixture() -> Self {
        Self {
            layouts: Default::default(),
            portraits: Default::default(),
            buttons: std::array::from_fn(|_| crate::ui::Surface::solid()),
            fonts: std::array::from_fn(|_| Default::default()),
            tabs: std::array::from_fn(|_| Default::default()),
            strings: Default::default(),
            category_titles: std::array::from_fn(|_| Default::default()),
        }
    }
}
