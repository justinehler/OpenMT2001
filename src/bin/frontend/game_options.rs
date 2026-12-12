//! In-game Options overlay. The supplied original recording places its four
//! rows in `main_menu.tm` MAIN_BUTT02..05, beneath the retained logo.
use crate::ui::Surface;
use openmt2001::content_path::ContentPath as _;
use openmt2001::{
    archive::ArchiveIndex,
    mesh::CachedMesh,
    render::{PreparedScene, Renderer},
    texture::TextureSet,
    ui_button::{self, Primitive, State},
    ui_mesh,
};
use std::{fs, path::Path};

const VIEW: [f32; 16] = [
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Continue,
    Save,
    Settings,
    Quit,
}

pub use openmt2001::human_dialog::quit::city as quit_dialog;

const LABEL_IDS: [usize; 4] = [1678, 1680, 1679, 1682];

fn labels_from_packed(
    installer: &Path,
    packed: &openmt2001::packed_language::PackedLanguage,
) -> Result<[Vec<u8>; 4], String> {
    let rows = packed.rows();
    let localized = crate::tooltip::localized_strings(installer, &rows)?;
    // Native in-game menu strings: Continue, Save Game, Settings, Quit.
    LABEL_IDS
        .map(|i| {
            localized
                .get(i)
                .cloned()
                .ok_or("original in-game Options label missing".to_owned())
        })
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?
        .try_into()
        .map_err(|_| "original in-game Options label count".to_owned())
}

pub struct Assets {
    base: Vec<Surface>,
    fonts: Vec<Surface>,
    tab: Vec<u8>,
    labels: [Vec<u8>; 4],
    bounds: [[f32; 4]; 4],
}

// This loader's own canonical pose is X/-Y. Original UI CULL_CW rejects
// positive screen area; keep front-facing indices in their original order.
// Only authored main_menu.tm triangles pass here, not logo/button/UI quads.
fn options_mesh_triangles<'a>(
    positions: &'a [[f32; 3]],
    indices: &'a [usize],
) -> impl Iterator<Item = [usize; 3]> + 'a {
    indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter_map(move |triangle| {
            let ids = [triangle[0], triangle[1], triangle[2]];
            let [a, b, c] = ids.map(|id| [positions[id][0], -positions[id][1]]);
            let area = (f64::from(b[0]) - f64::from(a[0])) * (f64::from(c[1]) - f64::from(a[1]))
                - (f64::from(b[1]) - f64::from(a[1])) * (f64::from(c[0]) - f64::from(a[0]));
            // Degenerates have no raster area; do not introduce an epsilon.
            (area.is_finite() && area < 0.).then_some(ids)
        })
}

impl Assets {
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_menu() -> Self {
        Self {
            base: Vec::new(),
            fonts: Vec::new(),
            tab: Vec::new(),
            labels: std::array::from_fn(|_| Vec::new()),
            bounds: [
                [0., 0., 10., 10.],
                [20., 0., 30., 10.],
                [40., 0., 50., 10.],
                [60., 0., 70., 10.],
            ],
        }
    }
    /// The bound main_menu.tm model, which takes the secondary group's fade
    /// (43bce0). 49e900's logo, painted after it, and the child buttons keep
    /// their own colours.
    fn backdrop(&self, panel_alpha: u8) -> crate::modal_frame::Backdrop<'_> {
        let mesh = &self.base[..self.base.len().saturating_sub(1)];
        crate::modal_frame::Backdrop::new(mesh, panel_alpha)
    }
    fn logo(&self) -> &[Surface] {
        &self.base[self.base.len().saturating_sub(1)..]
    }
    pub fn load(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        language: &Path,
    ) -> Result<Self, String> {
        let payload = |name: &str| -> Result<&[u8], String> {
            let e = index
                .find(name)
                .ok_or_else(|| format!("missing options asset {name}"))?;
            archive
                .get(e.offset as usize..(e.offset + e.length) as usize)
                .ok_or_else(|| format!("options asset {name} outside archive"))
        };
        let mesh = CachedMesh::parse(payload("gamedata2/brand_new_panels/main_menu.tm")?)?;
        let regions = ui_mesh::regions(&mesh, 0)?;
        // Native49e750 indexes the five-word descriptors at543a68. Their
        // first words name MAIN_BUTT02..05, resolved by43af30 unchanged.
        let bounds: [[f32; 4]; 4] = ["MAIN_BUTT02", "MAIN_BUTT03", "MAIN_BUTT04", "MAIN_BUTT05"]
            .map(|name| {
                regions
                    .iter()
                    .find(|r| r.name == name)
                    .map(|r| r.bounds)
                    .ok_or_else(|| format!("original options row {name} missing"))
            })
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| "original options rows missing")?;
        let pos = mesh.positions(0)?;
        let uv = mesh.uvs();
        let mut base = Vec::new();
        // Native 43c3a0 submits the complete main_menu.tm parent model before
        // 49e900 paints the logo and 43ed20 paints its child buttons.
        for part in &mesh.parts {
            let tex = TextureSet::parse(payload(mesh.texture_names[part.texture as usize])?)
                .map_err(|e| e.to_string())?;
            let mut s = Surface::from_cached_texture(&tex.textures[0]);
            let indices = part.vertex_indices().collect::<Vec<_>>();
            for triangle in options_mesh_triangles(&pos, &indices) {
                for i in triangle {
                    s.vertices
                        .push([pos[i][0], -pos[i][1], 0.5, 1., 1., 1., uv[i][0], uv[i][1]]);
                    s.alpha.push(255);
                }
            }
            if !s.vertices.is_empty() {
                base.push(s);
            }
        }
        let generic = TextureSet::parse(payload("gamedata2/GenericTextures640/textures.gtd")?)
            .map_err(|e| e.to_string())?;
        let mut logo = Surface::from_cached_texture(
            generic
                .textures
                .get(287)
                .ok_or("original Tycoon logo missing")?,
        );
        let [l, t, r, b] = regions[13].bounds;
        logo.quad(
            [[l, t], [l, b], [r, b], [r, t]],
            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            [0xffffffff; 4],
        );
        base.push(logo);
        let fonts = TextureSet::parse(payload("gamedata2/font640/textures.gtd")?)
            .map_err(|e| e.to_string())?
            .textures[8..10]
            .iter()
            .map(Surface::from_cached_texture)
            .collect();
        let tab = fs::read(installer.content_join("Standard/fonts/coppgoth23p.tab"))
            .map_err(|e| e.to_string())?;
        let packed =
            openmt2001::packed_language::PackedLanguage::load(&language.content_join("tycoon"))?;
        let labels = labels_from_packed(installer, &packed)?;
        Ok(Self {
            base,
            fonts,
            tab,
            labels,
            bounds,
        })
    }
    pub fn button(&self, pointer: [f32; 2]) -> Option<Button> {
        self.bounds
            .iter()
            .position(|&[l, t, r, b]| {
                pointer[0] >= l && pointer[0] <= r && pointer[1] >= t && pointer[1] <= b
            })
            .map(|i| {
                [
                    Button::Continue,
                    Button::Save,
                    Button::Settings,
                    Button::Quit,
                ][i]
            })
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn bounds(&self) -> [[f32; 4]; 4] {
        self.bounds
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn labels(&self) -> &[Vec<u8>; 4] {
        &self.labels
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn prepare(
        &self,
        renderer: &Renderer,
        hovered: Option<Button>,
        pressed: Option<Button>,
    ) -> Result<PreparedScene, String> {
        self.prepare_buttons(renderer, hovered, pressed, false, 255)
    }
    fn prepare_buttons(
        &self,
        renderer: &Renderer,
        hovered: Option<Button>,
        pressed: Option<Button>,
        save_disabled: bool,
        panel_alpha: u8,
    ) -> Result<PreparedScene, String> {
        let mut buttons = Surface::solid();
        let colors = [[0, 192, 0], [0, 0, 192], [110, 4, 171], [185, 7, 187]];
        let actions = [
            Button::Continue,
            Button::Save,
            Button::Settings,
            Button::Quit,
        ];
        for (i, &bounds) in self.bounds.iter().enumerate() {
            for primitive in ui_button::background(
                bounds,
                colors[i],
                State {
                    flag_330: (!save_disabled || actions[i] != Button::Save)
                        && pressed == Some(actions[i])
                        && hovered == pressed,
                    flag_334: (!save_disabled || actions[i] != Button::Save)
                        && pressed == Some(actions[i])
                        && hovered == pressed,
                    flag_335: hovered == Some(actions[i])
                        && (!save_disabled || actions[i] != Button::Save),
                    flag_333: save_disabled && actions[i] == Button::Save,
                },
            )? {
                match primitive {
                    Primitive::Gradient { bounds, colors } => buttons.rect(bounds, colors),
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
                            buttons.line(a, z, color);
                        }
                    }
                    Primitive::Line { start, end, color } => buttons.line(start, end, color),
                }
            }
        }
        let mut fonts = self.fonts.clone();
        for (i, label) in self.labels.iter().enumerate() {
            // Native 49e750 sets font4 and 440650 style9 on each row.
            crate::ui::button_label(
                &mut fonts,
                &self.tab,
                label,
                self.bounds[i],
                save_disabled && i == 1,
            )?;
        }
        let backdrop = self.backdrop(panel_alpha);
        let mut draws = backdrop.draws();
        draws.extend(self.logo().iter().map(Surface::draw));
        draws.push(buttons.draw());
        draws.extend(fonts.iter().map(Surface::draw));
        renderer.prepare(&draws, VIEW, None)
    }
}

#[derive(Default)]
pub struct View {
    pub open: bool,
    pub resume_running: bool,
    pub pressed: Option<Button>,
    held: bool,
    cue_latch: Option<Button>,
    pub prepared: Option<PreparedScene>,
    shown: Option<(Option<Button>, Option<Button>, u8)>,
    save_disabled: bool,
    pub quit_prompt: crate::prompt::State,
    pub quit_reply: Option<std::sync::mpsc::Receiver<Vec<crate::prompt::Request>>>,
}
impl View {
    pub fn open(&mut self, running: bool) {
        self.open = true;
        self.resume_running = running;
        self.pressed = None;
        self.held = false;
        self.cue_latch = None;
        self.save_disabled = false;
        self.shown = None;
    }
    pub fn close(&mut self) -> bool {
        let running = self.resume_running;
        self.open = false;
        self.pressed = None;
        self.held = false;
        self.cue_latch = None;
        self.prepared = None;
        self.shown = None;
        self.quit_prompt = crate::prompt::State::default();
        self.quit_reply = None;
        running
    }
    pub fn set_save_disabled(&mut self, disabled: bool) {
        if self.save_disabled != disabled {
            self.save_disabled = disabled;
            self.shown = None;
        }
    }
    pub fn enabled_cursor_hover(&self, assets: &Assets, pointer: Option<[f32; 2]>) -> bool {
        self.open
            && self.quit_prompt.request().is_none()
            && pointer
                .and_then(|p| assets.button(p))
                .is_some_and(|button| !self.save_disabled || button != Button::Save)
    }
    pub fn mouse(
        &mut self,
        assets: &Assets,
        pointer: Option<[f32; 2]>,
        pressed: bool,
    ) -> Option<Button> {
        if self.quit_prompt.request().is_some() {
            return None;
        }
        let hit = pointer
            .and_then(|p| assets.button(p))
            .filter(|button| !self.save_disabled || *button != Button::Save);
        if pressed {
            self.held = true;
            self.cue_latch = None;
            self.pressed = hit;
            None
        } else {
            self.held = false;
            self.cue_latch = None;
            let activation = (hit == self.pressed).then_some(hit).flatten();
            self.pressed = None;
            if activation == Some(Button::Quit) {
                let dialog = quit_dialog();
                self.quit_prompt.submit(crate::prompt::Request {
                    script: None,
                    dialog: Some(dialog),
                    title: dialog.title,
                    body: dialog.body,
                    dismissal_id: 0,
                    card: None,
                });
            }
            activation
        }
    }
    /// Generic 443360 buttons emit one light click on first held entry.
    /// Leaving clears the widget latch, so re-entry can sound again.
    pub fn pointer_click_cue(&mut self, assets: &Assets, pointer: Option<[f32; 2]>) -> bool {
        if !self.held {
            self.cue_latch = None;
            return false;
        }
        let hit = pointer
            .and_then(|point| assets.button(point))
            .filter(|button| !self.save_disabled || *button != Button::Save);
        let cue = hit.is_some() && hit != self.cue_latch;
        self.cue_latch = hit;
        cue
    }
    pub fn update(
        &mut self,
        assets: &Assets,
        renderer: &Renderer,
        pointer: Option<[f32; 2]>,
        panel_alpha: u8,
    ) -> Result<(), String> {
        if !self.open {
            return Ok(());
        }
        let hover = pointer
            .and_then(|p| assets.button(p))
            .filter(|button| !self.save_disabled || *button != Button::Save);
        let state = (hover, self.pressed, panel_alpha);
        if self.shown != Some(state) {
            self.prepared = Some(assets.prepare_buttons(
                renderer,
                hover,
                self.pressed,
                self.save_disabled,
                panel_alpha,
            )?);
            self.shown = Some(state);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Assets, Button, View};

    #[test]
    fn quit_fade_reaches_the_menu_model_but_not_the_logo() {
        // 49e970 raises Quit into the secondary group; 43bce0 fades the
        // main_menu.tm parts while 49e900's logo keeps full alpha.
        let mut assets = Assets::test_menu();
        let mut part = crate::ui::Surface::solid();
        part.rect([0., 0., 640., 480.], [0xffffffff; 4]);
        assets.base = vec![part.clone(), part.clone(), part];
        let backdrop = assets.backdrop(crate::modal_frame::SETTLED_ALPHA);
        let draws = backdrop.draws();
        assert_eq!(draws.len(), 2);
        for draw in &draws {
            assert_eq!(draw.diffuse_alpha.unwrap(), [125; 6]);
        }
        assert_eq!(assets.logo().len(), 1);
        assert_eq!(assets.logo()[0].alpha, [255; 6]);
    }

    #[test]
    fn options_cursor_tracks_hover_hold_disabled_save_and_quit_modal() {
        let assets = Assets::test_menu();
        let mut view = View::default();
        assert!(!view.enabled_cursor_hover(&assets, Some([5., 5.])));
        view.open(true);
        for x in [5., 25., 45., 65.] {
            let point = Some([x, 5.]);
            assert!(view.enabled_cursor_hover(&assets, point));
            view.mouse(&assets, point, true);
            assert!(view.enabled_cursor_hover(&assets, point));
            view.mouse(&assets, None, false);
        }
        view.set_save_disabled(true);
        assert!(!view.enabled_cursor_hover(&assets, Some([25., 5.])));
        assert!(view.enabled_cursor_hover(&assets, Some([5., 5.])));
        assert!(!view.enabled_cursor_hover(&assets, None));
        assert!(!view.enabled_cursor_hover(&assets, Some([90., 90.])));
        view.mouse(&assets, Some([65., 5.]), true);
        view.mouse(&assets, Some([65., 5.]), false);
        assert!(!view.enabled_cursor_hover(&assets, Some([5., 5.])));
    }

    #[test]
    fn options_generic_button_cue_tracks_held_entry_and_disabled_save() {
        let assets = Assets::test_menu();
        let mut view = View::default();
        view.open(false);
        assert_eq!(view.mouse(&assets, Some([5., 5.]), true), None);
        assert!(view.pointer_click_cue(&assets, Some([5., 5.])));
        assert!(!view.pointer_click_cue(&assets, Some([5., 5.])));
        assert!(!view.pointer_click_cue(&assets, None));
        assert!(view.pointer_click_cue(&assets, Some([5., 5.])));
        assert_eq!(
            view.mouse(&assets, Some([5., 5.]), false),
            Some(Button::Continue)
        );
        assert!(!view.pointer_click_cue(&assets, Some([5., 5.])));
        view.set_save_disabled(true);
        view.mouse(&assets, Some([25., 5.]), true);
        assert!(!view.pointer_click_cue(&assets, Some([25., 5.])));
        assert_eq!(view.mouse(&assets, Some([25., 5.]), false), None);
    }
}

#[cfg(test)]
mod mesh_culling_tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn options_own_pose_winding_degenerates_and_order() {
        // Raw mesh Y points up; the loader negates it before facing selection.
        let positions = [
            [0., 0., 3.],
            [0., -2., 3.],
            [3., -2., 3.],
            [3., 0., 3.],
            [1.5, -1., 3.],
        ];
        let indices = [0, 2, 1, 0, 1, 2, 0, 4, 2, 0, 0, 1, 0, 2, 3];
        assert_eq!(
            options_mesh_triangles(&positions, &indices).collect::<Vec<_>>(),
            [[0, 1, 2], [0, 2, 3]]
        );
        let reflected = positions.map(|[x, y, z]| [x, -y, z]);
        assert_eq!(
            options_mesh_triangles(&reflected, &indices).collect::<Vec<_>>(),
            [[0, 2, 1]]
        );
        let moved = positions.map(|[x, y, _]| [x * 2. + 11., y * 3. - 7., -99.]);
        assert_eq!(
            options_mesh_triangles(&moved, &indices).collect::<Vec<_>>(),
            [[0, 1, 2], [0, 2, 3]]
        );
        assert_eq!(
            options_mesh_triangles(&positions, &[0, 4, 2, 0, 0, 1]).count(),
            0
        );
    }
    fn guard(bytes: &[u8], expected: &str) {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut child = Command::new("sha256sum")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("fixture checks require sha256sum");
        child.stdin.take().unwrap().write_all(bytes).unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        assert_eq!(
            std::str::from_utf8(&output.stdout)
                .unwrap()
                .split_whitespace()
                .next(),
            Some(expected)
        );
    }
    fn guarded(path: &Path, expected: &str) -> Vec<u8> {
        let bytes = fs::read(path).unwrap();
        guard(&bytes, expected);
        bytes
    }
    struct Supplied {
        directory: Vec<u8>,
        archive: Vec<u8>,
        installer: PathBuf,
        language: PathBuf,
    }
    impl Supplied {
        fn read() -> Self {
            let directory = fs::read(openmt2001::fixtures::path("ARCHIVE_DIR")).unwrap();
            let archive = fs::read(openmt2001::fixtures::path("ARCHIVE_BIN")).unwrap();
            let installer = openmt2001::fixtures::path("PARAMETERS")
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .to_path_buf();
            let language = openmt2001::fixtures::path("OPTIONS_LANGUAGE");
            guarded(
                &installer.join("Standard/fonts/coppgoth23p.tab"),
                "5e5ac4756550b3b22058510de5fafa31114709b10735fdfb41823b7d283ac300",
            );
            guarded(
                &language.join("tycoon.off"),
                "54a2c8adf44e37138bcaf36bf9c9218e0543880e308a0b9cc9a883ee98265b4d",
            );
            guarded(
                &language.join("tycoon.bin"),
                "4d5e302035f3579d2c0cb8cd35a58abae5ea6d8159e6c3661bef091fedff6c38",
            );
            for (name, hash) in [
                (
                    "tycoon.off",
                    "0cb07d00caba4717e0ae7ee5a757ce9e2a18eb3b3013d5812e9da485a1090f3a",
                ),
                (
                    "tycoon.bin",
                    "42696b634f2b7517a645516317341cf40ed2d25efe6931e033f65c527a3d28e1",
                ),
            ] {
                guarded(&installer.join("Standard/fonts/board/usa").join(name), hash);
            }
            let supplied = Self {
                directory,
                archive,
                installer,
                language,
            };
            for (name, hash) in [
                (
                    "gamedata2/brand_new_panels/main_menu.tm",
                    "3b06d3a1a95600814b7ba56e7e47e936ee4a37e0014d4ddca6745cdc6c4ce3e8",
                ),
                (
                    "FRONT_END_BLUE_BOARD.TT",
                    "6b36529ac23bdfbeadc166a9838d8ed2dc716aad52093ffad4f77a30158772a0",
                ),
                (
                    "front_end_background_blue.tt",
                    "c43054ad3f84223b7719938db42b92675648f361d47a1f1acf842dfecd2957bb",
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
                guard(supplied.payload(name), hash);
            }
            supplied
        }
        fn payload(&self, name: &str) -> &[u8] {
            let index = ArchiveIndex::parse(&self.directory, self.archive.len() as u64).unwrap();
            let e = index.find(name).unwrap();
            &self.archive[e.offset as usize..(e.offset + e.length) as usize]
        }
        fn assets(&self) -> Assets {
            let index = ArchiveIndex::parse(&self.directory, self.archive.len() as u64).unwrap();
            Assets::load(&index, &self.archive, &self.installer, &self.language).unwrap()
        }
    }
    #[test]
    #[ignore = "SHA-pinned original main-menu mesh/materials/language and sha256sum"]
    fn supplied_options_mesh_faces_regions_materials_and_logo() {
        let supplied = Supplied::read();
        let mesh =
            CachedMesh::parse(supplied.payload("gamedata2/brand_new_panels/main_menu.tm")).unwrap();
        assert_eq!(
            (mesh.vertex_count, mesh.parts.len(), mesh.frames),
            (92, 14, 1)
        );
        let pos = mesh.positions(0).unwrap();
        let uv = mesh.uvs();
        let regions = ui_mesh::regions(&mesh, 0).unwrap();
        assert_eq!(regions.len(), 14); // regions come from the full unfiltered mesh
        assert_eq!(
            regions.iter().map(|r| r.part).collect::<Vec<_>>(),
            (0..14).collect::<Vec<_>>()
        );
        assert_eq!(regions[13].name, "MAIN_TYCOON_LOGO");
        assert_eq!(regions[4].name, "MAIN_DR_LOGO");
        assert_eq!(regions[5].name, "MAIN_INFOGRAMES_LOGO");
        let mut retained = Vec::new();
        let mut rejected = Vec::new();
        let mut front_count = 0;
        let mut back_count = 0;
        for (part_id, part) in mesh.parts.iter().enumerate() {
            let indices = part.vertex_indices().collect::<Vec<_>>();
            let visible = options_mesh_triangles(&pos, &indices).collect::<Vec<_>>();
            if part_id < 4 {
                assert_eq!(
                    visible
                        .iter()
                        .flat_map(|t| t.iter().copied())
                        .collect::<Vec<_>>(),
                    indices
                );
                retained.push(part_id);
                front_count += visible.len();
            } else {
                assert!(visible.is_empty(), "layout part{part_id} became visible");
                rejected.push(part_id);
                back_count += indices.len() / 3;
            }
        }
        assert_eq!(retained, [0, 1, 2, 3]);
        assert_eq!(front_count, 26);
        assert_eq!(rejected, (4..14).collect::<Vec<_>>());
        assert_eq!(back_count, 20);
        let assets = supplied.assets(); // actual production upload path
        assert_eq!(assets.base.len(), 5); // four mesh surfaces + real logo
        for (part_id, actual) in assets.base[..4].iter().enumerate() {
            let part = &mesh.parts[part_id];
            let expected = part
                .vertex_indices()
                .map(|i| [pos[i][0], -pos[i][1], 0.5, 1., 1., 1., uv[i][0], uv[i][1]])
                .collect::<Vec<_>>();
            assert_eq!(
                actual.vertices, expected,
                "original retained part/order{part_id}"
            );
            assert_eq!(actual.alpha, vec![255; expected.len()]);
            let tex =
                TextureSet::parse(supplied.payload(mesh.texture_names[part.texture as usize]))
                    .unwrap();
            let material = &tex.textures[0];
            assert_eq!(
                (actual.width, actual.height, actual.pixels.as_slice()),
                (material.width, material.height, material.texels)
            );
            assert!(matches!(
                actual.draw().mode,
                openmt2001::render::SurfaceMode::Overlay
            ));
        }
        // All layout boxes remain queryable from the original mesh. Only
        // their raster triangles are filtered; these bounds are not rebuilt.
        for (part, region) in mesh.parts[..14].iter().zip(&regions[..14]) {
            let points = part.vertex_indices().map(|i| pos[i]).collect::<Vec<_>>();
            let bounds = points.iter().fold(
                [
                    f32::INFINITY,
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                    f32::NEG_INFINITY,
                ],
                |b, p| {
                    [
                        b[0].min(p[0]),
                        b[1].min(-p[1]),
                        b[2].max(p[0]),
                        b[3].max(-p[1]),
                    ]
                },
            );
            assert_eq!(region.bounds, bounds);
        }
        for (slot, button) in [
            Button::Continue,
            Button::Save,
            Button::Settings,
            Button::Quit,
        ]
        .into_iter()
        .enumerate()
        {
            let bounds = regions[slot + 7].bounds;
            assert_eq!(assets.bounds[slot], bounds);
            assert_eq!(
                assets.button([(bounds[0] + bounds[2]) * 0.5, (bounds[1] + bounds[3]) * 0.5]),
                Some(button)
            );
        }
        let background =
            TextureSet::parse(supplied.payload("front_end_background_blue.tt")).unwrap();
        assert!(
            background.textures[0]
                .texels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 128)
        );
        for part in 3..14 {
            assert!(
                mesh.texture_names[mesh.parts[part].texture as usize]
                    .eq_ignore_ascii_case("front_end_background_blue.tt")
            );
        }
        let generic =
            TextureSet::parse(supplied.payload("gamedata2/GenericTextures640/textures.gtd"))
                .unwrap();
        // #712: this expected logo retains the stored generic-collection texels.
        let mut logo = Surface::from_cached_texture(&generic.textures[287]);
        let [l, t, r, b] = regions[13].bounds;
        logo.quad(
            [[l, t], [l, b], [r, b], [r, t]],
            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            [0xffffffff; 4],
        );
        let actual = &assets.base[4];
        assert_eq!(actual.vertices, logo.vertices);
        assert_eq!(actual.alpha, logo.alpha);
        assert_eq!(
            (actual.width, actual.height, &actual.pixels),
            (logo.width, logo.height, &logo.pixels)
        );
    }
    #[test]
    #[cfg(feature = "capture")]
    #[ignore = "SHA-pinned supplied assets, offscreen GPU and output filename"]
    fn capture_options_menu_over_nonuniform_underlay() {
        let supplied = Supplied::read();
        let assets = supplied.assets();
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let panel = assets.prepare(&renderer, None, None).unwrap();
        let mut checker = Surface::solid();
        for row in 0..15 {
            for col in 0..20 {
                let rgb = if (row + col) % 2 == 0 {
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
                    [rgb; 4],
                );
            }
        }
        let underlay = renderer.prepare(&[checker.draw()], VIEW, None).unwrap();
        let path = std::env::var("OPENMT2001_OPTIONS_CAPTURE_PATH").unwrap();
        crate::capture_test::capture_overlay(&renderer, &underlay, &panel, &path);
    }

    #[test]
    fn options_labels_resolve_canonical_ids_on_shifted_and_identity_banks() {
        let write_bank = |dir: &Path, rows: &[Vec<u8>]| {
            fs::create_dir_all(dir).unwrap();
            let off: Vec<u8> = rows
                .iter()
                .flat_map(|r| u16::try_from(r.len()).unwrap().to_le_bytes())
                .collect();
            fs::write(dir.join("tycoon.off"), off).unwrap();
            fs::write(dir.join("tycoon.bin"), rows.concat()).unwrap();
        };

        let scratch = openmt2001::fixtures::ScratchDirectory::new("GAME_OPTIONS_LANGUAGE");
        let root = scratch.0.clone();
        let alphabet: Vec<u8> = (0..95).collect();
        let board_dir = root.join("Standard/fonts/board/usa");
        write_bank(&board_dir, &[alphabet.clone(), b"board-row-1".to_vec()]);

        // Shifted bank: 3 deleted rows at canonical 10..13, so canonical
        // 1678, 1680, 1679, 1682 map to native 1675, 1677, 1676, 1679.
        let shifted_dir = root.join("shifted");
        let mut shifted_rows = vec![alphabet.clone()];
        shifted_rows.extend((1..2247).map(|i| format!("shifted-native-{i}").into_bytes()));
        write_bank(&shifted_dir, &shifted_rows);
        let shifted = openmt2001::packed_language::PackedLanguage::load_with_offset_runs(
            &shifted_dir.join("tycoon"),
            2250,
            &[(0, 0, 10), (13, 10, 2237)],
        )
        .unwrap();
        let shifted_labels = super::labels_from_packed(&root, &shifted).unwrap();
        assert_eq!(
            shifted_labels,
            [
                b"shifted-native-1675".to_vec(),
                b"shifted-native-1677".to_vec(),
                b"shifted-native-1676".to_vec(),
                b"shifted-native-1679".to_vec(),
            ]
        );

        // Identity bank: canonical IDs resolve unchanged.
        let identity_dir = root.join("identity");
        let mut identity_rows = vec![alphabet];
        identity_rows.extend((1..2250).map(|i| format!("identity-row-{i}").into_bytes()));
        write_bank(&identity_dir, &identity_rows);
        let identity =
            openmt2001::packed_language::PackedLanguage::load(&identity_dir.join("tycoon"))
                .unwrap();
        let identity_labels = super::labels_from_packed(&root, &identity).unwrap();
        assert_eq!(
            identity_labels,
            [
                b"identity-row-1678".to_vec(),
                b"identity-row-1680".to_vec(),
                b"identity-row-1679".to_vec(),
                b"identity-row-1682".to_vec(),
            ]
        );

        let _ = fs::remove_dir_all(&root);
    }
}
