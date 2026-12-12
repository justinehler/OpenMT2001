//! Native profile store and original login/registration panel presentation.
//! Original profiles stay private immutable inputs; this host writes only V2 data.
use crate::ui::{self, Surface};
use openmt2001::content_path::ContentPath as _;
use openmt2001::{
    archive::ArchiveIndex,
    mesh::CachedMesh,
    render::{PreparedScene, Renderer},
    texture::TextureSet,
    ui_mesh,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn profile_item<'a, T>(items: &'a [T], index: usize, file: &str) -> Result<&'a T, String> {
    items.get(index).ok_or_else(|| format!("OpenMT2001 cannot use profile asset '{file}': required item {index} is missing. Re-copy the complete archive from your original game, or choose another source in setup."))
}

/// Startup needs the profile controls as well as a valid collection header.
/// A short but parseable archive must return an error before any screen indexes it.
pub fn validate_profile_textures(bytes: &[u8]) -> Result<TextureSet<'_>, String> {
    openmt2001::player_config::validate_profile_textures(bytes)
}

pub struct Profiles {
    pub names: Vec<String>,
    pub current: Option<usize>,
    path: PathBuf,
    observed: std::cell::RefCell<Option<Vec<u8>>>,
}
impl Profiles {
    /// The selected player's name as original code-page bytes: the identity
    /// that keys every V2 file of the profile, and the player name sessions
    /// draw through the language's glyph row.
    pub fn current_code_page(&self) -> Option<Vec<u8>> {
        let name = self.names.get(self.current?)?;
        Some(ui::text_field::code_page(name))
    }
    fn clear_orphan_progress(&self, name: &str) -> Result<(), String> {
        let root = self.path.parent().ok_or("profile directory")?;
        let path = crate::campaign_store::profile_path(root, &ui::text_field::code_page(name));
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }
    fn clear_orphan_options(&self, name: &str) -> Result<(), String> {
        let root = self.path.parent().ok_or("profile directory")?;
        let identity = ui::text_field::code_page(name);
        crate::preferred_token::clear(root, &identity)?;
        let path = crate::profile_settings::profile_path(root, &identity);
        let session = crate::profile_settings::session_name_path(
            &crate::save_menu::selected_profile_root(root, &identity),
        );
        match fs::remove_file(session) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
        match fs::remove_file(path.with_extension("board")) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }
    fn clear_orphan_saves(&self, name: &str) -> Result<(), String> {
        let root = self.path.parent().ok_or("profile directory")?;
        crate::save_menu::clear_profile_saves(root, &ui::text_field::code_page(name))
    }
    fn delete_chosen(&mut self, index: usize) -> Result<(), String> {
        let name = self.names.remove(index);
        self.current = self.current.and_then(|current| {
            if current == index {
                None
            } else if current > index {
                Some(current - 1)
            } else {
                Some(current)
            }
        });
        let _lock = self.save_and_hold()?;
        // Hold the index lock until cleanup finishes, so another instance
        // cannot re-register this identity while its files are being removed.
        // Once the profile list is published, a cleanup error must not roll
        // the in-memory selection back to a deleted profile. Cleanup belongs
        // only to this confirmed deletion, never to later registration.
        if let Err(error) = self.clear_orphan_progress(&name) {
            eprintln!("Profile progress cleanup: {error}");
        }
        if let Err(error) = self.clear_orphan_options(&name) {
            eprintln!("Profile options cleanup: {error}");
        }
        if let Err(error) = self.clear_orphan_saves(&name) {
            eprintln!("Profile saves cleanup: {error}");
        }
        Ok(())
    }
    fn load(root: PathBuf) -> Result<Self, String> {
        openmt2001::durable_write::source_paths::check_profile(&root).map_err(|e| e.to_string())?;
        let path = root.join("profiles.txt");
        let raw = match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self {
                    names: vec![],
                    current: None,
                    observed: Default::default(),
                    path,
                });
            }
            Err(e) => return Err(e.to_string()),
        };
        let mut lines = raw.lines();
        let version = lines.next().ok_or("missing profile file header")?;
        let framed = match version {
            "OpenMT2001 profiles 1" => false,
            "OpenMT2001 profiles 2" => true,
            _ => return Err("unsupported V2 profile file".into()),
        };
        if framed && lines.next().is_none_or(str::is_empty) {
            return Err("missing profile revision".into());
        }
        let selected = lines
            .next()
            .ok_or("missing selected profile")?
            .parse::<i32>()
            .map_err(|e| e.to_string())?;
        let names: Vec<String> = if framed {
            use sha2::{Digest, Sha256};
            let count = lines
                .next()
                .ok_or("missing profile count")?
                .parse::<usize>()
                .map_err(|e| e.to_string())?;
            let names: Vec<_> = lines.by_ref().take(count).map(str::to_owned).collect();
            let checksum = lines.next().ok_or("incomplete profile index")?;
            if names.len() != count || lines.next().is_some() {
                return Err("invalid profile count".into());
            }
            let (body, _) = raw
                .strip_suffix('\n')
                .and_then(|raw| raw.rsplit_once('\n'))
                .ok_or("incomplete profile index")?;
            let expected = format!(
                "sha256:{:x}",
                Sha256::digest(format!("{body}\n").as_bytes())
            );
            if checksum != expected {
                return Err("profile index checksum mismatch".into());
            }
            names
        } else {
            lines.map(str::to_owned).collect()
        };
        if names.iter().any(|n| !valid_name(n))
            || names
                .iter()
                .enumerate()
                .any(|(i, n)| names[..i].contains(n))
        {
            return Err("invalid V2 profile name".into());
        }
        let current = if selected < 0 {
            None
        } else {
            Some(selected as usize)
        };
        if current.is_some_and(|i| i >= names.len()) {
            return Err("selected profile outside list".into());
        }
        Ok(Self {
            names,
            current,
            observed: std::cell::RefCell::new(Some(raw.into_bytes())),
            path,
        })
    }
    /// The player list as the window opens it. Files the player owns that
    /// cannot be used never end the start: a damaged `profiles.txt` is kept
    /// under another name and an empty list is started (so the player lands
    /// on Registration), and the player's folders are looked over. The notices
    /// say what was found and done, in the player's words.
    pub fn load_or_recover(root: PathBuf) -> (Self, Vec<String>) {
        let mut notices = openmt2001::user_files::survey_folders(&root);
        let store = match Self::load(root.clone()) {
            Ok(store) => store,
            Err(reason) => {
                let path = root.join("profiles.txt");
                eprintln!("Player list {} cannot be used: {reason}", path.display());
                let kept = openmt2001::user_files::keep_or_block(&path);
                notices.insert(0, openmt2001::user_files::player_list_damaged(&path, &kept));
                Self {
                    names: vec![],
                    current: None,
                    // A list that could not be moved still stands on disk; with
                    // nothing observed, a save refuses instead of writing over it.
                    observed: Default::default(),
                    path,
                }
            }
        };
        (store, notices)
    }
    fn save(&self) -> Result<(), String> {
        self.save_and_hold().map(drop)
    }
    fn save_and_hold(&self) -> Result<fs::File, String> {
        use sha2::{Digest, Sha256};
        let mut stage =
            openmt2001::durable_write::PreparedWrite::new(&self.path).map_err(unwritable)?;
        let latest = match fs::read(stage.destination()) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(unwritable(error)),
        };
        if latest.is_some() && self.observed.borrow().is_none() {
            // The list on disk was never read successfully (it could not be
            // used and could not be moved aside): never write over it.
            return Err("Cannot save: the player list file is not usable. Restart.".into());
        }
        if latest != *self.observed.borrow() {
            return Err(
                "Player list changed in another instance; restart this instance before editing players"
                    .into(),
            );
        }
        // A fresh revision also distinguishes delete/re-registration of the
        // same name. Count and checksum detect complete-line truncation. The
        // legacy reader above remains available for existing profile indexes.
        static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let revision = SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut raw = format!(
            "OpenMT2001 profiles 2\n{}-{timestamp}-{revision}\n{}\n{}\n{}",
            std::process::id(),
            self.current.map_or(-1, |i| i as i32),
            self.names.len(),
            self.names
                .iter()
                .map(|n| format!("{n}\n"))
                .collect::<String>()
        );
        let checksum = format!("sha256:{:x}\n", Sha256::digest(raw.as_bytes()));
        raw.push_str(&checksum);
        let bytes = raw.into_bytes();
        stage.write_and_sync(&bytes).map_err(unwritable)?;
        stage
            .publish_and_hold(true, || {
                self.observed.replace(Some(bytes));
            })
            .map_err(unwritable)
    }
}
/// The one line Registration has room for when the player list cannot be
/// written (the folder is read-only, or no permission, or the disk is full).
fn unwritable(error: impl std::fmt::Display) -> String {
    openmt2001::user_files::write_failed_line("Player list", &error.to_string(), 60)
}
/// A stored or entered profile name: printable Windows-1252 text within the
/// editor's 128-byte hard cap. Width and the filename filter are input rules
/// (443aa0), so names saved before they applied still load. 495ed0 refuses
/// only an empty name: one made of spaces is a name like any other.
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= ui::text_field::HARD_CAP
        && name
            .chars()
            .all(|c| ui::text_field::windows_1252(c).is_some_and(|b| b >= 32))
}
// Picker admission is separate from registration's editor rules. Keep
// inaccessible identities in storage so opening or saving the list is lossless.
fn picker_name(name: &str) -> bool {
    ui::text_field::code_page(name).len()
        <= openmt2001::gameplay_values::panels::PROFILE_PICKER_NAME_MAX_BYTES
}
pub use openmt2001::profile::default_directory;

struct Assets {
    base: Vec<Surface>,
    modal: Vec<Surface>,
    bounds: Vec<[f32; 4]>,
    confirm: Vec<[f32; 4]>,
    fonts: Vec<Surface>,
    tab: Vec<u8>,
    /// Language row 0: code-page byte minus 32 to glyph index.
    glyph_map: Vec<u8>,
    list_fonts: Vec<Surface>,
    list_tab: Vec<u8>,
    list_layout: openmt2001::frontend_list::Layout,
    labels: Vec<Vec<u8>>,
    slider_textures: Vec<Surface>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Notice {
    Delete,
    Duplicate,
}

pub struct Profile {
    assets: Assets,
    pub store: Profiles,
    pub visible: bool,
    pub name: Option<String>,
    first_registration: bool,
    chosen: Option<usize>,
    list_held: bool,
    first: usize,
    error: Option<String>,
    notice: Option<Notice>,
    /// What the engine found wrong with the player's files while opening, in
    /// the player's words. The window shows each once, over whatever screen.
    pub notices: Vec<String>,
    notice_keys: crate::desktop_quit::Modal,
    pointer_position: Option<[f32; 2]>,
    pub ui_tick: u32,
}
const PROFILE_SCROLL: [f32; 4] = [440., 200., 456., 287.];
fn action_button_enabled(chosen: bool, modal: bool, i: usize) -> bool {
    !modal && i < 4 && (i == 0 || chosen)
}
impl Profile {
    pub fn caret_pulses(&self) -> bool {
        self.visible && self.name.is_some() && self.notice.is_none()
    }

    /// Registration enables the full CONFIRM_TEXT input region, including its
    /// vertical padding (0x495b50); its hit handler selects cursor1 (0x443860).
    pub fn name_cursor_hover(&self, p: [f32; 2], button_held: bool) -> bool {
        self.caret_pulses()
            && !button_held
            && openmt2001::ui_mesh::parent_hit(self.assets.confirm[3], p, [0.; 2])
    }

    /// Registration and Player Selection use generic buttons (4959f0,
    /// 498420): enabled action hits request cursor1 through 442760.
    pub fn action_cursor_hover(&self, p: [f32; 2]) -> bool {
        self.visible && self.hit(p).is_some_and(|i| i < 4)
    }

    pub fn load(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        strings: &[&[u8]],
        root: PathBuf,
    ) -> Result<Self, String> {
        let payload = |name: &str| -> Result<&[u8], String> {
            let e = index
                .find(name)
                .ok_or_else(|| format!("missing profile asset {name}"))?;
            archive
                .get(e.offset as usize..(e.offset + e.length) as usize)
                .ok_or("profile asset range".into())
        };
        let mesh = CachedMesh::parse(payload("gamedata2\\brand_new_panels\\login_select.tm")?)?;
        let regions = ui_mesh::regions(&mesh, 0)?;
        let pos = mesh.positions(0)?;
        let uv = mesh.uvs();
        let mut base = vec![];
        for part in mesh.parts.iter().take(4).chain(mesh.parts.get(6)) {
            let tex = TextureSet::parse(payload(profile_item(
                &mesh.texture_names,
                part.texture as usize,
                "login_select.tm",
            )?)?)
            .map_err(|e| e.to_string())?;
            let mut s =
                Surface::from_cached_texture(profile_item(&tex.textures, 0, "profile texture")?);
            for i in part.vertex_indices() {
                let pos = profile_item(&pos, i, "login_select.tm positions")?;
                let uv = profile_item(&uv, i, "login_select.tm UVs")?;
                s.vertices
                    .push([pos[0], -pos[1], 0.5, 1., 1., 1., uv[0], uv[1]]);
                s.alpha.push(255);
            }
            base.push(s);
        }
        let generic =
            validate_profile_textures(payload("gamedata2\\GenericTextures640\\textures.gtd")?)?;
        let mut slider_textures = vec![Surface::solid(); 109];
        for first in [105, 93] {
            for state in 0..4 {
                slider_textures[first + state] = Surface::from_cached_texture(
                    generic
                        .textures
                        .get(first + state)
                        .ok_or("original Profile scrollbar arrow missing")?,
                );
            }
        }
        for (part, texture) in [(7, 287), (8, 273), (9, 274)] {
            let mut s = Surface::from_cached_texture(profile_item(
                &generic.textures,
                texture,
                "GenericTextures640/textures.gtd",
            )?);
            let [l, t, r, b] = profile_item(&regions, part, "login_select.tm")?.bounds;
            s.quad(
                [[l, t], [l, b], [r, b], [r, t]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [0xffffffff; 4],
            );
            base.push(s);
        }
        let mesh = CachedMesh::parse(payload("gamedata2\\brand_new_panels\\confirm_panel.tm")?)?;
        let confirm = ui_mesh::regions(&mesh, 0)?
            .into_iter()
            .map(|r| r.bounds)
            .collect();
        let pos = mesh.positions(0)?;
        let uv = mesh.uvs();
        let tex = TextureSet::parse(payload(profile_item(
            &mesh.texture_names,
            0,
            "confirm_panel.tm",
        )?)?)
        .map_err(|e| e.to_string())?;
        let mut border =
            Surface::from_cached_texture(profile_item(&tex.textures, 0, "profile texture")?);
        for i in profile_item(&mesh.parts, 0, "confirm_panel.tm")?.vertex_indices() {
            let pos = profile_item(&pos, i, "confirm_panel.tm positions")?;
            let uv = profile_item(&uv, i, "confirm_panel.tm UVs")?;
            border
                .vertices
                .push([pos[0], -pos[1], 0.5, 1., 1., 1., uv[0], uv[1]]);
            border.alpha.push(255);
        }
        let fonts = TextureSet::parse(payload("gamedata2\\font640\\textures.gtd")?)
            .map_err(|e| e.to_string())?
            .textures
            .get(2..4)
            .ok_or("profile font640/textures.gtd is incomplete")?
            .iter()
            .map(Surface::from_cached_texture)
            .collect();
        let tab = fs::read(installer.content_join("Standard/fonts/tahoma12bldnoantip.tab"))
            .map_err(|e| e.to_string())?;
        let list_tab = fs::read(installer.content_join("Standard/fonts/tahoma10bldnoantip.tab"))
            .map_err(|e| e.to_string())?;
        let list_fonts = TextureSet::parse(payload("gamedata2\\font640\\textures.gtd")?)
            .map_err(|e| e.to_string())?
            .textures
            .get(6..8)
            .ok_or("profile font640/textures.gtd is incomplete")?
            .iter()
            .map(Surface::from_cached_texture)
            .collect();
        let mut list_bounds = profile_item(&regions, 5, "login_select.tm")?.bounds;
        // 42e000 insets the text viewport vertically by one on each edge;
        // 42df90 uses font3, gap2, and scroll=-1 (cancelling its top inset).
        list_bounds[3] -= 2.;
        let metric = openmt2001::frontend_list::Layout::from_font(list_bounds, &list_tab)?;
        let list_layout = openmt2001::frontend_list::Layout::new(list_bounds, metric.pitch, 0.)?;
        let labels = [1430, 1434, 1435, 1439, 0x662, 0x645]
            .iter()
            .map(|&i| {
                strings
                    .get(i)
                    .map(|s| s.to_vec())
                    .ok_or("profile language ID".to_string())
            })
            .collect::<Result<Vec<_>, _>>()?;
        let (store, notices) = Profiles::load_or_recover(root);
        let mut profile = Self::from_store(
            Assets {
                base,
                modal: vec![border],
                bounds: regions.into_iter().map(|r| r.bounds).collect(),
                confirm,
                fonts,
                tab,
                glyph_map: strings
                    .first()
                    .ok_or("profile language glyph row missing")?
                    .to_vec(),
                list_fonts,
                list_tab,
                list_layout,
                labels,
                slider_textures,
            },
            store,
        );
        profile.notices = notices;
        Ok(profile)
    }
    fn from_store(assets: Assets, store: Profiles) -> Self {
        // 491835..49184d opens registration instead of the main menu when
        // profile discovery returns no entries. Menu presents this after the intro.
        let first_registration = !store.names.iter().any(|name| picker_name(name));
        let chosen = store.current.filter(|&i| picker_name(&store.names[i]));
        Self {
            assets,
            store,
            visible: first_registration,
            name: first_registration.then(String::new),
            first_registration,
            chosen,
            list_held: false,
            first: 0,
            error: None,
            notice: None,
            notices: Vec::new(),
            notice_keys: Default::default(),
            pointer_position: None,
            ui_tick: 0,
        }
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn selection_layout_for_test(
        &self,
    ) -> (Option<usize>, usize, openmt2001::frontend_list::Layout) {
        (self.chosen, self.first, self.assets.list_layout)
    }
    fn picker_entries(&self) -> impl Iterator<Item = (usize, &String)> {
        self.store
            .names
            .iter()
            .enumerate()
            .filter(|(_, name)| picker_name(name))
    }
    fn picker_len(&self) -> usize {
        self.picker_entries().count()
    }
    fn picker_row(&self, index: usize) -> Option<usize> {
        self.picker_entries().position(|(i, _)| i == index)
    }
    pub fn open_selection(&mut self) {
        self.visible = true;
        self.list_held = false;
        self.name = None;
        self.first_registration = false;
        self.rescan_selection();
    }
    fn rescan_selection(&mut self) {
        // 498a00, 495f3c and 498d1f rescan on open, after New, and after
        // deletion. 4988ff..498941 selects the active identity and sets both
        // the list and scrollbar to zero or the active row minus capacity + 1.
        self.chosen = self.store.current.filter(|&i| self.picker_row(i).is_some());
        let rows = self.assets.list_layout.visible_rows();
        self.first = self.chosen.and_then(|i| self.picker_row(i)).map_or_else(
            || self.first.min(self.picker_len().saturating_sub(rows)),
            |row| (row + 1).saturating_sub(rows),
        );
    }
    fn open_notice(&mut self, notice: Notice) {
        self.notice = Some(notice);
        self.notice_keys.open(self.pointer_position);
    }
    pub fn prompt_pending(&self) -> bool {
        self.notice.is_some()
    }
    pub fn generic_prompt(&self) -> Option<crate::human_dialog::Dialog> {
        use crate::human_dialog::{Argument, Dialog};
        let mut dialog = Dialog {
            portrait: crate::human_dialog::NO_PORTRAIT,
            timeout: false,
            ..Default::default()
        };
        match self.notice? {
            Notice::Duplicate => {
                // 495f8f..496007; reply 495ea0 reopens registration on OK.
                dialog.title = 0x6cd;
                dialog.body = 0x6ce;
                dialog.buttons = [0x467, 0];
                dialog.button_count = 1;
                dialog.callback = 0x495ea0;
            }
            Notice::Delete => {
                // 498eab..498f47; zero reply deletes, one preserves selection.
                dialog.title = 0x663;
                dialog.body = 0x666;
                dialog.buttons = [0x664, 0x665];
                dialog.button_count = 2;
                dialog.callback = 0x498c70;
                // 498f15 passes the stored code-page name itself to 441150.
                let name = self.store.names.get(self.chosen?)?;
                dialog.arguments[0] = Argument::name(&ui::text_field::code_page(name));
                dialog.argument_count = 1;
            }
        }
        Some(dialog)
    }
    pub fn ui_event1(&mut self, sample: crate::desktop_quit::Sample) -> bool {
        let edges = self.notice_keys.event1(sample);
        let mut replied = false;
        for (button, edge) in edges.into_iter().enumerate() {
            if edge && self.prompt_pending() {
                self.activate(button);
                replied = true;
            }
        }
        replied
    }
    pub fn modal_open(&self) -> bool {
        self.name.is_some() || self.notice.is_some()
    }
    pub fn count(&self) -> usize {
        if let Some(dialog) = self.generic_prompt() {
            return dialog.button_count;
        }
        if self.first_registration {
            1
        } else if self.name.is_some() || self.notice.is_some() {
            2
        } else {
            4 + self.store.names.len()
                + if self.picker_len() > self.assets.list_layout.visible_rows() {
                    3
                } else {
                    0
                }
        }
    }
    // 4985f0 constructs the vertical scrollbar; 431f50 gives its arrows mode4.
    pub fn scroll_arrow(&self, i: usize) -> bool {
        self.visible
            && self.name.is_none()
            && self.notice.is_none()
            && self.picker_len() > self.assets.list_layout.visible_rows()
            && (4 + self.store.names.len()..6 + self.store.names.len()).contains(&i)
    }
    /// The four LOGIN_SELECT action children are generic 43ed20 buttons.
    /// Selected-player actions carry the same disabled admission as their art.
    pub fn generic_button_enabled(&self, i: usize) -> bool {
        action_button_enabled(
            self.chosen.is_some(),
            self.name.is_some() || self.notice.is_some(),
            i,
        )
    }
    pub fn modal_button_enabled(&self, i: usize) -> bool {
        match i {
            0 => self.name.as_ref().is_none_or(|name| valid_name(name)),
            1 => !self.first_registration,
            _ => false,
        }
    }
    pub fn hit(&self, p: [f32; 2]) -> Option<usize> {
        let hit = |[l, t, r, b]: [f32; 4]| p[0] >= l && p[0] <= r && p[1] >= t && p[1] <= b;
        if self.notice.is_some() {
            return None; // Menu owns shared prompt geometry.
        }
        if self.name.is_some() {
            return [4, 6].iter().enumerate().find_map(|(i, &part)| {
                (self.modal_button_enabled(i) && hit(self.assets.confirm[part])).then_some(i)
            });
        }
        for (i, part) in [11, 10, 13, 12].iter().enumerate() {
            if self.generic_button_enabled(i) && hit(self.assets.bounds[*part]) {
                return Some(i);
            }
        }
        if self.picker_len() > self.assets.list_layout.visible_rows() {
            for (part, bounds) in ui::slider_arrows(PROFILE_SCROLL, true)
                .into_iter()
                .enumerate()
            {
                if hit(bounds) {
                    return Some(4 + self.store.names.len() + part);
                }
            }
            if hit(ui::slider_track(PROFILE_SCROLL, true)) {
                return Some(4 + self.store.names.len() + 2);
            }
        }
        self.assets
            .list_layout
            .hit(p, self.first, self.picker_len())
            .and_then(|row| self.picker_entries().nth(row))
            .map(|(index, _)| 4 + index)
    }
    pub fn back(&mut self) {
        // 495d1a..495d45 disables Back only for startup registration.
        if self.first_registration || self.notice.is_some() {
            return; // Warning replies use Return/Backspace, not Escape.
        }
        self.error = None;
        if self.name.take().is_none() {
            self.visible = false;
        }
    }
    /// Glyph indices for a player name in any of the original fonts.
    pub fn name_glyphs(&self, name: &str) -> Vec<u8> {
        ui::text_field::FieldFont {
            tab: &self.assets.tab,
            map: &self.assets.glyph_map,
        }
        .glyphs(name)
    }
    pub fn input(&mut self, text: &str) {
        if self.notice.is_some() {
            return;
        }
        if let Some(name) = &mut self.name {
            // 495b50 configures the registration field filename-safe, 90 px.
            let font = ui::text_field::FieldFont {
                tab: &self.assets.tab,
                map: &self.assets.glyph_map,
            };
            ui::text_field::Rule::PROFILE_NAME.type_text(name, text, font);
            self.error = None;
        }
    }
    pub fn erase(&mut self) {
        if self.notice.is_some() {
            return;
        }
        if let Some(name) = &mut self.name {
            name.pop();
            self.error = None;
        }
    }
    pub fn reveal(&mut self, index: usize) {
        if self.name.is_none()
            && self.notice.is_none()
            && index >= 4
            && let Some(row) = self.picker_row(index - 4)
        {
            if row < self.first {
                self.first = row;
            } else if row >= self.first + self.assets.list_layout.visible_rows() {
                self.first = row + 1 - self.assets.list_layout.visible_rows();
            }
        }
    }
    pub fn scroll(&mut self, delta: i32) {
        if self.name.is_some() || self.notice.is_some() {
            return;
        }
        self.first = (self.first as i32 + delta).clamp(
            0,
            self.picker_len()
                .saturating_sub(self.assets.list_layout.visible_rows()) as i32,
        ) as usize;
    }
    pub fn prompt_mouse(&mut self, down: bool, hit: Option<usize>) -> bool {
        if let Some(button) = self.notice_keys.left(down, hit) {
            self.activate(button);
            return true;
        }
        false
    }
    pub fn prompt_right(&mut self, down: bool) {
        self.notice_keys.right(down);
    }
    pub fn cancel_input(&mut self) {
        self.pointer_position = None;
        self.list_held = false;
        self.notice_keys.cancel_pointer();
    }
    pub fn prompt_controls(&self) -> &crate::desktop_quit::Modal {
        &self.notice_keys
    }
    pub fn pointer(&mut self, p: [f32; 2]) {
        self.pointer_position = Some(p);
        self.notice_keys.cursor(p);
    }
    pub fn is_list_row(&self, target: Option<usize>) -> bool {
        target.is_some_and(|i| i >= 4 && i < 4 + self.store.names.len())
    }
    pub fn list_captured(&self) -> bool {
        self.visible && self.name.is_none() && self.notice.is_none() && self.list_held
    }
    /// Service 0x42eae0 phase 5, or clear its capture on release.
    /// 0x42e410 retains the entire list after the first held sample.
    pub fn list_mouse(&mut self, held: bool, target: Option<usize>) -> bool {
        if !held || self.name.is_some() || self.notice.is_some() {
            self.list_held = false;
            return self.name.is_none() && self.notice.is_none() && self.is_list_row(target);
        }
        let row = target.filter(|_| self.is_list_row(target)).map(|i| i - 4);
        let in_list = row.is_some()
            || self.pointer_position.is_some_and(|[x, y]| {
                let [l, t, r, b] = self.assets.bounds[5];
                x >= l && x <= r && y >= t && y <= b
            });
        if !self.list_held && in_list {
            self.list_held = true;
            if let Some(row) = row {
                self.chosen = Some(row);
            }
        }
        row.is_some()
    }
    pub fn drag_track(&mut self, origin: Option<usize>, p: [f32; 2]) -> bool {
        if self.name.is_some()
            || self.notice.is_some()
            || self.picker_len() <= self.assets.list_layout.visible_rows()
            || origin != Some(4 + self.store.names.len() + 2)
        {
            return false;
        }
        let maximum = self
            .picker_len()
            .saturating_sub(self.assets.list_layout.visible_rows()) as i32;
        let next = ui::slider_selection(ui::slider_track(PROFILE_SCROLL, true), p[1], maximum, true)
            as usize;
        let changed = next != self.first;
        self.first = next;
        changed
    }
    pub fn is_scroll_track(&self, index: Option<usize>) -> bool {
        self.picker_len() > self.assets.list_layout.visible_rows()
            && index == Some(4 + self.store.names.len() + 2)
    }
    pub fn activate(&mut self, index: usize) {
        self.error = None;
        let before = (self.store.names.clone(), self.store.current, self.chosen);
        let result = (|| -> Result<(), String> {
            if let Some(notice) = self.notice {
                if index > 1 {
                    return Ok(());
                }
                self.notice = None;
                self.notice_keys = Default::default();
                // 42a2dc delivers Backspace even to one-button records;
                // 495ea0 reopens registration only for reply zero. Original
                // +498 marks New from selection (the inverse of startup);
                // neither warning reply changes it or opens Player Selection.
                if notice == Notice::Duplicate {
                    if index == 0 {
                        // 495ea0 presents registration through 495cd0, which
                        // clears and focuses the field and disables empty OK.
                        self.name = Some(String::new());
                    } else if !self.first_registration {
                        self.name = None;
                    }
                }
                if notice == Notice::Delete
                    && index == 0
                    && let Some(i) = self.chosen
                {
                    self.store.delete_chosen(i)?;
                    self.rescan_selection();
                }
                return Ok(());
            }
            if let Some(name) = &self.name {
                if index == 1 {
                    self.back();
                    return Ok(());
                }
                // 495ef8/496015 ignores an empty OK and retains input focus.
                if name.is_empty() {
                    return Ok(());
                }
                if !valid_name(name) {
                    return Err("Enter a player name".into());
                }
                if self.store.names.contains(name) {
                    self.open_notice(Notice::Duplicate);
                    return Ok(());
                }
                // A lost index does not make surviving profile files disposable.
                // Re-registering this encoded identity recovers its existing data.
                self.store.names.push(name.clone());
                self.chosen = Some(self.store.names.len() - 1);
                self.store.current = self.chosen;
                self.store.save()?;
                self.name = None;
                // 495f27..495f5c returns New to Player Selection, but the
                // first registration admits the new player to the main menu.
                if self.first_registration {
                    self.visible = false;
                    self.first_registration = false;
                } else {
                    self.open_selection();
                }
                return Ok(());
            }
            if index < 4 && !self.generic_button_enabled(index) {
                return Ok(());
            }
            let scroll_base = 4 + self.store.names.len();
            if (scroll_base..scroll_base + 3).contains(&index) {
                match index - scroll_base {
                    0 => self.scroll(-1),
                    1 => self.scroll(1),
                    _ => {
                        if let Some(point) = self.pointer_position {
                            let maximum = self
                                .picker_len()
                                .saturating_sub(self.assets.list_layout.visible_rows())
                                as i32;
                            self.first = ui::slider_selection(
                                ui::slider_track(PROFILE_SCROLL, true),
                                point[1],
                                maximum,
                                true,
                            ) as usize;
                        }
                    }
                }
                return Ok(());
            }
            match index {
                0 => self.name = Some(String::new()),
                1 => {
                    if self.chosen.is_some() {
                        self.open_notice(Notice::Delete);
                    }
                }
                // 498f52 (OK) and 498f81 (Back) both read the list's
                // highlighted row and join activate_profile at 498fae.
                2 | 3 => {
                    if self.chosen.is_some() {
                        self.store.current = self.chosen;
                        self.store.save()?;
                        self.visible = false;
                    }
                }
                i => {
                    if self.picker_row(i - 4).is_some() {
                        self.chosen = Some(i - 4);
                    }
                }
            }
            Ok(())
        })();
        if let Err(e) = result {
            (self.store.names, self.store.current, self.chosen) = before;
            self.error = Some(e);
        }
    }
    pub fn draw(
        &self,
        renderer: &Renderer,
        selected: Option<usize>,
        pressed: bool,
        panel_alpha: u8,
    ) -> Result<PreparedScene, String> {
        let mut shapes = Surface::solid();
        let mut slider_shapes = Surface::solid();
        let mut slider_controls = Vec::new();
        let mut fonts = self.assets.fonts.clone();
        let mut list_fonts = self.assets.list_fonts.clone();
        let [l, t, r, b] = self.assets.bounds[5];
        shapes.rect([l, t, r, b], [0xbb000a28; 4]);
        shapes.rect(
            self.assets.bounds[4],
            [0xff909090, 0xff909090, 0x80909090, 0x80909090],
        );
        let mut title = self.assets.bounds[4];
        title[1] += 4.;
        ui::text(
            &mut fonts,
            &self.assets.tab,
            &self.assets.labels[4],
            title,
            true,
            0xffffffff,
        )?;
        for (visible_row, (i, name)) in self
            .picker_entries()
            .skip(self.first)
            .enumerate()
            .take(self.assets.list_layout.visible_rows())
        {
            let mut row = self.assets.list_layout.text_bounds(visible_row);
            row[0] += 2.;
            if self.chosen == Some(i) {
                // Profile's separate 42e430 widget uses a full-pitch bar at +2.
                let pitch = self.assets.list_layout.pitch;
                let top = t + visible_row as f32 * pitch + 2.;
                // 0x42e430 paints this list itself but reads the shared selection colour at 0x536294.
                shapes.rect(
                    [l, top, r, top + pitch],
                    [openmt2001::frontend_list::SELECTED_COLOR; 4],
                );
            }
            let encoded = self.name_glyphs(name);
            ui::text_widget_style0(
                &mut list_fonts,
                &self.assets.list_tab,
                &encoded,
                row,
                0xffffffff,
            )?;
        }
        let scroll_base = 4 + self.store.names.len();
        ui::Slider {
            bounds: PROFILE_SCROLL,
            vertical: true,
            value: self.first as f32,
            range: [
                0.,
                self.picker_len()
                    .saturating_sub(self.assets.list_layout.visible_rows()) as f32,
            ],
            pointer: self.pointer_position,
            pressed: (pressed
                && selected.is_some_and(|i| (scroll_base..scroll_base + 3).contains(&i)))
            .then_some(self.pointer_position)
            .flatten(),
        }
        .paint(
            &mut slider_shapes,
            &mut slider_controls,
            &self.assets.slider_textures,
        );
        for (i, part) in [11, 10, 13, 12].iter().enumerate() {
            let bounds = self.assets.bounds[*part];
            let disabled = ((1..=3).contains(&i) && self.chosen.is_none())
                || ((self.name.is_some() || self.notice.is_some()) && i != 0);
            ui::button(
                &mut shapes,
                bounds,
                [[166, 133, 0], [175, 6, 6], [80, 148, 34], [175, 6, 6]][i],
                selected == Some(i),
                pressed && selected == Some(i),
                disabled,
            )?;
            // Player Selection action builder 498420 selects style 9.
            ui::text_widget_style9(
                &mut fonts,
                &self.assets.tab,
                &self.assets.labels[i],
                bounds,
                if disabled { 0xff808080 } else { 0xffffffff },
            )?;
        }
        let mut modal = Surface::solid();
        let mut modal_fonts = self.assets.fonts.clone();
        let modal_open = self.name.is_some() && self.notice.is_none();
        if modal_open {
            modal.rect(self.assets.confirm[1], [0xaa000000; 4]);
            modal.rect(
                self.assets.confirm[2],
                [0xff909090, 0xff909090, 0x80909090, 0x80909090],
            );
            let mut title = self.assets.confirm[2];
            title[1] += 4.;
            ui::text(
                &mut modal_fonts,
                &self.assets.tab,
                &self.assets.labels[5],
                title,
                true,
                0xffffffff,
            )?;
            let mut input = self.assets.confirm[3];
            input[1] += 10.;
            input[3] -= 10.;
            modal.rect(
                input,
                [0xff002896; 4], // Registration painter 495e5e.
            );
            let encoded = self.name_glyphs(self.name.as_deref().unwrap_or(""));
            // Registration configures style 4 on the full CONFIRM_TEXT region.
            ui::text_entry(
                &mut modal_fonts,
                &mut modal,
                &self.assets.tab,
                &encoded,
                self.assets.confirm[3],
                true,
                true,
                self.ui_tick,
            )?;
            for (i, part) in [4, 6].iter().enumerate() {
                let bounds = self.assets.confirm[*part];
                ui::button(
                    &mut modal,
                    bounds,
                    if i == 0 { [80, 148, 34] } else { [175, 6, 6] },
                    selected == Some(i),
                    pressed && selected == Some(i),
                    !self.modal_button_enabled(i),
                )?;
                // Registration action builder 4959f0 selects style 9.
                ui::text_widget_style9(
                    &mut modal_fonts,
                    &self.assets.tab,
                    &self.assets.labels[if i == 0 { 2 } else { 3 }],
                    bounds,
                    if i == 1 && self.first_registration {
                        0xff808080
                    } else {
                        0xffffffff
                    },
                )?;
            }
        }
        if let Some(error) = &self.error {
            let encoded: Vec<_> = error
                .bytes()
                .filter(|c| (32..127).contains(c))
                .take(60)
                .map(|c| c - 32)
                .collect();
            ui::text(
                &mut modal_fonts,
                &self.assets.tab,
                &encoded,
                [20., 465., 620., 480.],
                true,
                0xffff9999,
            )?;
        }
        let backdrop = crate::modal_frame::Backdrop::new(&self.assets.base[..5], panel_alpha);
        let mut draws = Vec::new();
        if !self.first_registration {
            draws.extend(backdrop.draws());
            draws.extend(self.assets.base[5..].iter().map(Surface::draw));
            draws.push(shapes.draw());
            draws.push(slider_shapes.draw());
            draws.extend(slider_controls.iter().map(Surface::draw));
            draws.extend(fonts.iter().map(Surface::draw));
            draws.extend(list_fonts.iter().map(Surface::draw));
        }
        if modal_open {
            draws.extend(self.assets.modal.iter().map(Surface::draw));
            draws.push(modal.draw());
        }
        draws.extend(modal_fonts.iter().map(Surface::draw));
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
}

#[cfg(test)]
mod tests {
    use super::{Assets, PROFILE_SCROLL, Profile, Profiles, action_button_enabled};
    use crate::ui;
    use std::{fs, path::PathBuf};

    pub(super) fn synthetic_assets() -> Assets {
        let mut confirm = vec![[0.; 4]; 7];
        confirm[4] = [200., 265., 300., 290.];
        confirm[6] = [340., 265., 440., 290.];
        let (tab, glyph_map) = ui::text_field::synthetic_font();
        Assets {
            base: vec![],
            modal: vec![],
            bounds: vec![[0.; 4]; 14],
            confirm,
            fonts: vec![],
            tab,
            glyph_map,
            list_fonts: vec![],
            list_tab: vec![],
            list_layout: openmt2001::frontend_list::Layout::new([198., 200., 440., 285.], 11., 0.)
                .unwrap(),
            labels: vec![],
            slider_textures: vec![],
        }
    }
    /// Empty the registration field the only way the original offers:
    /// Backspace removes one trailing byte at a time (443aa0).
    fn clear_name(profile: &mut Profile) {
        for _ in 0..profile.name.as_ref().map_or(0, |name| name.chars().count()) {
            profile.erase();
        }
        assert_eq!(profile.name.as_deref(), Some(""));
    }

    #[test]
    fn registration_name_cursor_uses_full_field_and_respects_modal_and_buttons() {
        let scratch = Scratch::new();
        let mut profile = scratch.load();
        profile.assets.confirm[3] = [200., 200., 440., 250.];
        for point in [[201., 201.], [320., 225.], [439., 249.]] {
            assert!(profile.name_cursor_hover(point, false));
            assert!(!profile.name_cursor_hover(point, true));
        }
        for point in [
            [199., 225.],
            [441., 225.],
            [320., 199.],
            [320., 251.],
            [250., 275.],
        ] {
            assert!(!profile.name_cursor_hover(point, false));
        }
        profile.notice = Some(super::Notice::Duplicate);
        assert!(!profile.name_cursor_hover([320., 225.], false));
        profile.notice = None;
        profile.name = None;
        assert!(!profile.name_cursor_hover([320., 225.], false));
        profile.name = Some(String::new());
        profile.visible = false;
        assert!(!profile.name_cursor_hover([320., 225.], false));
    }

    #[test]
    fn profile_action_cursor_follows_registration_and_selection_enabled_states() {
        let scratch = Scratch::new();
        let mut profile = scratch.load();
        let ok = [250., 275.];
        let back = [390., 275.];
        assert!(!profile.action_cursor_hover(ok));
        assert!(!profile.action_cursor_hover(back)); // first-launch Back
        profile.input("Alice");
        assert!(profile.action_cursor_hover(ok));
        assert!(!profile.action_cursor_hover(back));
        clear_name(&mut profile);
        assert!(!profile.action_cursor_hover(ok));

        profile.first_registration = false;
        assert!(profile.action_cursor_hover(back));
        profile.input("Alice");
        assert!(profile.action_cursor_hover(ok));
        profile.notice = Some(super::Notice::Duplicate);
        assert!(!profile.action_cursor_hover(ok));
        assert!(!profile.action_cursor_hover(back));
        profile.notice = None;

        profile.name = None;
        for (i, part) in [11, 10, 13, 12].into_iter().enumerate() {
            let left = 100. + i as f32 * 100.;
            profile.assets.bounds[part] = [left, 320., left + 80., 350.];
        }
        profile.store.names = vec!["Alice".into(); 12];
        for chosen in [None, Some(0)] {
            profile.chosen = chosen;
            for i in 0..4 {
                assert_eq!(
                    profile.action_cursor_hover([140. + i as f32 * 100., 335.]),
                    i == 0 || chosen.is_some(),
                    "selection action {i}, chosen {chosen:?}"
                );
            }
        }
        assert!(!profile.action_cursor_hover([220., 205.])); // list row
        assert!(!profile.action_cursor_hover([448., 240.])); // scrollbar
        assert!(!profile.action_cursor_hover([20., 20.]));
        profile.notice = Some(super::Notice::Delete);
        assert!(!profile.action_cursor_hover([140., 335.]));
        profile.notice = None;
        profile.visible = false;
        assert!(!profile.action_cursor_hover([140., 335.]));
    }
    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            let root = openmt2001::fixtures::unique_scratch("PROFILE_SELECTION_TESTS");
            Self(root)
        }
        fn load(&self) -> Profile {
            Profile::from_store(synthetic_assets(), Profiles::load(self.0.clone()).unwrap())
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn picker_omits_long_encoded_names_without_removing_stored_profiles() {
        let scratch = Scratch::new();
        fs::create_dir_all(&scratch.0).unwrap();
        let short = "é".repeat(31); // 62 UTF-8 bytes, 31 code-page bytes
        let long = "x".repeat(32);
        let saved = format!("OpenMT2001 profiles 1\n1\n{long}\n{short}\nBirch\n");
        fs::write(scratch.0.join("profiles.txt"), saved).unwrap();
        let mut profile = scratch.load();
        profile.open_selection();
        assert_eq!(profile.hit([210., 205.]), Some(5));
        assert_eq!(profile.hit([210., 216.]), Some(6));
        assert_eq!(profile.hit([210., 227.]), None);
        assert_eq!(profile.selection_layout_for_test().0, Some(1));
        profile.pointer([210., 216.]);
        assert!(profile.list_mouse(true, profile.hit([210., 216.])));
        profile.list_mouse(false, None);
        profile.activate(2);
        assert_eq!(profile.store.current_code_page().unwrap(), b"Birch");
        let mut reopened = scratch.load();
        assert_eq!(reopened.store.names, [long, short, "Birch".into()]);
        reopened.store.current = Some(0);
        reopened.open_selection();
        assert_eq!(reopened.selection_layout_for_test().0, None);
        assert!(!reopened.generic_button_enabled(2));
    }

    #[test]
    fn stale_profile_deletion_cannot_remove_a_reregistered_identity() {
        let scratch = Scratch::new();
        let mut first = scratch.load();
        first.input("Cedar");
        first.activate(0);
        let mut stale = scratch.load();
        first.store.delete_chosen(0).unwrap();
        let mut replacement = scratch.load();
        replacement.input("Cedar");
        replacement.activate(0);
        assert!(replacement.error.is_none());
        let progress = crate::campaign_store::profile_path(&scratch.0, b"Cedar");
        fs::create_dir_all(progress.parent().unwrap()).unwrap();
        fs::write(&progress, b"Pk4!fresh#n7").unwrap();
        assert!(stale.store.delete_chosen(0).is_err());
        assert_eq!(fs::read(&progress).unwrap(), b"Pk4!fresh#n7");
        assert_eq!(scratch.load().store.names, ["Cedar"]);
    }
    #[test]
    fn framed_profile_index_refuses_a_complete_line_truncated_prefix() {
        let scratch = Scratch::new();
        let mut profile = scratch.load();
        profile.input("Cedar");
        profile.activate(0);
        let path = scratch.0.join("profiles.txt");
        let raw = fs::read_to_string(&path).unwrap();
        let prefix = raw
            .lines()
            .take(5)
            .map(|line| format!("{line}\n"))
            .collect::<String>();
        fs::write(&path, prefix).unwrap();
        assert!(Profiles::load(scratch.0.clone()).is_err());
    }

    #[test]
    fn stale_profile_registration_cannot_discard_a_newer_registration() {
        let scratch = Scratch::new();
        let mut first = scratch.load();
        let mut second = scratch.load();
        first.input("Cedar");
        first.activate(0);
        assert!(first.error.is_none());
        second.input("Willow");
        second.activate(0);
        let reopened = scratch.load();
        assert!(reopened.store.names.iter().any(|name| name == "Cedar"));
        // A stale edit may be refused, but must never replace Cedar's entry.
        if second.error.is_none() {
            assert!(reopened.store.names.iter().any(|name| name == "Willow"));
        }
    }

    #[test]
    fn first_launch_registration_blocks_back_and_requires_a_name() {
        let scratch = Scratch::new();
        let mut profile = scratch.load();
        assert!(profile.visible);
        assert_eq!(profile.name.as_deref(), Some(""));
        assert_eq!(profile.count(), 1, "keyboard navigation cannot select Back");
        assert_eq!(profile.hit([250., 275.]), None, "empty OK is disabled");
        assert_eq!(profile.hit([390., 275.]), None, "Back is disabled");
        profile.activate(0);
        assert!(profile.error.is_none(), "empty OK only retains name entry");
        assert!(profile.visible && profile.name.is_some());
        assert!(profile.store.names.is_empty());
        profile.input("Alice");
        assert_eq!(profile.hit([250., 275.]), Some(0));
        profile.back(); // Escape uses this same route from Menu::back.
        profile.activate(1); // Button activation cannot bypass admission.
        assert!(profile.visible);
        assert_eq!(profile.name.as_deref(), Some("Alice"));
        assert!(!scratch.0.join("profiles.txt").exists());
    }

    #[test]
    fn first_registration_selects_and_persists_then_relaunch_opens_normal_menu() {
        let scratch = Scratch::new();
        let mut profile = scratch.load();
        profile.input("Alice");
        profile.activate(0);
        assert!(profile.error.is_none());
        assert!(!profile.visible && profile.name.is_none());
        assert_eq!(profile.store.names, ["Alice"]);
        assert_eq!(profile.store.current, Some(0));
        let mut relaunched = scratch.load();
        assert!(!relaunched.visible && relaunched.name.is_none());
        assert_eq!(relaunched.store.current, Some(0));
        // Discovery uses the profile list, even if no current row was saved.
        relaunched.store.current = None;
        relaunched.store.save().unwrap();
        assert!(!scratch.load().visible);
    }

    #[test]
    fn registration_after_index_loss_preserves_surviving_profile_files() {
        let scratch = Scratch::new();
        let mut profile = scratch.load();
        profile.input("Birch");
        profile.activate(0);
        assert!(profile.error.is_none());
        let identity = b"Birch";
        let selected = crate::save_menu::selected_profile_root(&scratch.0, identity);
        let options = crate::profile_settings::profile_path(&scratch.0, identity);
        let paths = [
            crate::campaign_store::profile_path(&scratch.0, identity),
            options.clone(),
            options.with_extension("board"),
            crate::preferred_token::path(&scratch.0, identity),
            crate::profile_settings::session_name_path(&selected),
            selected.join("saves").join("Invented.sav"),
        ];
        for (i, path) in paths.iter().enumerate() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, format!("invented surviving data {i}")).unwrap();
        }
        fs::remove_file(scratch.0.join("profiles.txt")).unwrap();

        let mut recovered = scratch.load();
        recovered.input("Birch");
        recovered.activate(0);
        assert!(recovered.error.is_none(), "{:?}", recovered.error);
        assert_eq!(scratch.load().store.current_code_page().unwrap(), identity);
        for (i, path) in paths.iter().enumerate() {
            assert_eq!(
                fs::read(path).unwrap(),
                format!("invented surviving data {i}").as_bytes()
            );
        }

        // An explicit confirmed Delete still owns removal of these files.
        recovered.open_selection();
        recovered.activate(1);
        recovered.activate(0);
        assert!(recovered.error.is_none());
        for path in paths {
            assert!(
                !path.exists(),
                "{} survived confirmed Delete",
                path.display()
            );
        }
    }

    #[test]
    fn opening_selection_reveals_active_row_on_every_open() {
        let scratch = Scratch::new();
        for (active, first) in [(0, 0), (3, 0), (6, 0), (7, 1), (9, 3)] {
            let mut profile = Profile::from_store(
                synthetic_assets(),
                Profiles {
                    names: (0..12).map(|i| format!("Player {i}")).collect(),
                    current: Some(active),
                    observed: std::cell::RefCell::new(
                        fs::read(scratch.0.join("profiles.txt")).ok(),
                    ),
                    path: scratch.0.join("profiles.txt"),
                },
            );
            assert_eq!(profile.assets.list_layout.visible_rows(), 7);
            profile.open_selection();
            assert_eq!((profile.chosen, profile.first), (Some(active), first));
            // Scroll away and highlight a different player without accepting it.
            profile.scroll(if first == 0 { 5 } else { -5 });
            profile.activate(4 + (active + 1) % 12);
            profile.back();
            profile.open_selection();
            assert_eq!((profile.chosen, profile.first), (Some(active), first));
            let visible_row = active - first;
            assert_eq!(
                profile.hit([210., 205. + visible_row as f32 * 11.]),
                Some(4 + active)
            );
        }
    }

    #[test]
    fn new_and_delete_rescan_and_reveal_the_active_identity() {
        let scratch = Scratch::new();
        let mut profile = Profile::from_store(
            synthetic_assets(),
            Profiles {
                names: (0..9).map(|i| format!("Player {i}")).collect(),
                current: Some(8),
                observed: std::cell::RefCell::new(fs::read(scratch.0.join("profiles.txt")).ok()),
                path: scratch.0.join("profiles.txt"),
            },
        );
        profile.open_selection();
        profile.scroll(-2);
        profile.activate(0);
        profile.input("New Player");
        profile.activate(0);
        assert!(profile.error.is_none(), "{:?}", profile.error);
        assert!(profile.visible && profile.name.is_none());
        assert_eq!(
            (profile.store.current, profile.chosen, profile.first),
            (Some(9), Some(9), 3)
        );
        profile.scroll(-3);
        profile.activate(4); // Delete a different player, leaving the active one.
        profile.activate(1);
        profile.activate(0);
        assert_eq!(
            (profile.store.current, profile.chosen, profile.first),
            (Some(8), Some(8), 2)
        );
        profile.store.current = Some(1);
        profile.scroll(10);
        profile.activate(4 + 7);
        profile.activate(1);
        profile.activate(0);
        assert_eq!(
            (profile.store.current, profile.chosen, profile.first),
            (Some(1), Some(1), 0)
        );
        profile.activate(1); // Deleting the active identity leaves no highlight.
        profile.activate(0);
        assert_eq!((profile.store.current, profile.chosen), (None, None));
    }

    #[test]
    fn selection_ok_and_back_commit_the_highlighted_identity() {
        for action in [2, 3] {
            let scratch = Scratch::new();
            let store = Profiles {
                names: vec!["Alice".into(), "Bob".into()],
                current: Some(0),
                observed: std::cell::RefCell::new(fs::read(scratch.0.join("profiles.txt")).ok()),
                path: scratch.0.join("profiles.txt"),
            };
            store.save().unwrap();
            let mut profile = scratch.load();
            profile.open_selection();
            profile.activate(5); // Highlight Bob; Alice is still active.
            assert_eq!(profile.store.current_code_page().unwrap(), b"Alice");
            profile.activate(action);
            assert!(!profile.visible);
            assert!(profile.error.is_none());
            assert_eq!(profile.store.current_code_page().unwrap(), b"Bob");
            assert_eq!(scratch.load().store.current, Some(1));
        }
    }

    #[test]
    fn opening_selection_reveals_the_saved_active_profile() {
        let scratch = Scratch::new();
        for current in 0..12 {
            Profiles {
                names: (1..=12).map(|i| format!("Player{i}")).collect(),
                current: Some(current),
                observed: std::cell::RefCell::new(fs::read(scratch.0.join("profiles.txt")).ok()),
                path: scratch.0.join("profiles.txt"),
            }
            .save()
            .unwrap();
            let mut profile = scratch.load();
            assert_eq!(profile.assets.list_layout.visible_rows(), 7);
            profile.open_selection();
            assert_eq!(profile.first, (current + 1).saturating_sub(7));
            assert_eq!(profile.chosen, Some(current));
            assert!(profile.visible && profile.name.is_none());
            assert!(current >= profile.first && current < profile.first + 7);
            if current >= 7 {
                assert_eq!(current - profile.first, 6, "active row is last visible");
            }
        }
    }

    #[test]
    fn reopening_selection_restores_active_highlight_and_viewport_after_scrolling() {
        let scratch = Scratch::new();
        for current in [Some(0), Some(6), Some(7), Some(11), None] {
            let mut profile = Profile::from_store(
                synthetic_assets(),
                Profiles {
                    names: (1..=12).map(|i| format!("Player{i}")).collect(),
                    current,
                    observed: std::cell::RefCell::new(
                        fs::read(scratch.0.join("profiles.txt")).ok(),
                    ),
                    path: scratch.0.join("profiles.txt"),
                },
            );
            profile.open_selection();
            let initial_first = profile.first;
            profile.scroll(if initial_first == 0 { 5 } else { -5 });
            assert_ne!(profile.first, initial_first);
            // 498a00 clears selection but only an active-name match in
            // 498850 writes the scroll position; no match keeps the viewport.
            let expected_first = if current.is_some() {
                initial_first
            } else {
                profile.first
            };
            let target = profile.first + 4;
            assert!(profile.list_mouse(true, Some(target)));
            assert_ne!(profile.chosen, current);
            profile.back();
            assert!(!profile.visible);
            profile.open_selection();
            assert_eq!(profile.first, expected_first);
            assert_eq!(profile.chosen, current);
            assert_eq!(profile.store.current, current);
            assert!(!profile.list_held);
        }
    }

    #[test]
    fn selection_back_without_a_highlight_preserves_active_profile_and_panel() {
        let scratch = Scratch::new();
        let mut profile = Profile::from_store(
            synthetic_assets(),
            Profiles {
                names: vec!["Alice".into()],
                current: Some(0),
                observed: std::cell::RefCell::new(fs::read(scratch.0.join("profiles.txt")).ok()),
                path: scratch.0.join("profiles.txt"),
            },
        );
        profile.store.save().unwrap();
        profile.open_selection();
        profile.chosen = None;
        // 498f8c..498f8f returns before disabling the panel or activating.
        profile.activate(3);
        assert!(profile.visible);
        assert_eq!(profile.store.current, Some(0));
        assert_eq!(scratch.load().store.current, Some(0));
    }

    #[test]
    fn selection_back_after_deletion_uses_the_rescanned_active_row_or_no_selection() {
        for deleted in 0..3 {
            let scratch = Scratch::new();
            let mut profile = Profile::from_store(
                synthetic_assets(),
                Profiles {
                    names: vec!["Alice".into(), "Bob".into(), "Carol".into()],
                    current: Some(2),
                    observed: std::cell::RefCell::new(
                        fs::read(scratch.0.join("profiles.txt")).ok(),
                    ),
                    path: scratch.0.join("profiles.txt"),
                },
            );
            profile.open_selection();
            profile.activate(4 + deleted);
            profile.activate(1);
            profile.activate(0); // Confirm deletion through the real reply path.
            // The scan reselects surviving Carol at her new index.
            let active = profile.store.current;
            assert_eq!(active, (deleted != 2).then_some(1));
            assert_eq!(profile.chosen, active);
            profile.activate(3);
            assert_eq!(profile.visible, active.is_none());
            assert_eq!(profile.store.current, active);
            profile.open_selection();
            profile.activate(4); // Highlight the first surviving row.
            let expected = profile.store.names[0].clone();
            profile.activate(3);
            assert!(!profile.visible);
            assert_eq!(profile.store.current, Some(0));
            assert_eq!(scratch.load().store.names[0], expected);
            assert_eq!(scratch.load().store.current, Some(0));
        }
    }

    #[test]
    fn registration_field_applies_the_shared_name_rule() {
        let scratch = Scratch::new();
        let mut profile = scratch.load();
        // 90 px of the registration font: 7 W (84 px), or exactly 30 i.
        profile.input(&"W".repeat(20));
        assert_eq!(profile.name.as_deref(), Some("W".repeat(7).as_str()));
        clear_name(&mut profile);
        profile.input(&"i".repeat(40));
        assert_eq!(profile.name.as_deref(), Some("i".repeat(30).as_str()));
        clear_name(&mut profile);
        profile.input("Ren\u{e9}e: A/B?");
        assert_eq!(profile.name.as_deref(), Some("Ren\u{e9}e AB"));
        assert_eq!(
            profile.name_glyphs("\u{e9}"),
            [0xe9 - 0xc0 + 112],
            "high bytes draw through the language row"
        );
        profile.activate(0);
        assert!(profile.error.is_none());
        // The name round-trips through profiles.txt, and its files are keyed
        // by its code-page bytes.
        let relaunched = scratch.load();
        assert_eq!(relaunched.store.names, ["Ren\u{e9}e AB"]);
        let identity = relaunched.store.current_code_page().unwrap();
        assert_eq!(identity, b"Ren\xe9e AB");
        assert_eq!(
            crate::campaign_store::profile_path(&scratch.0, &identity)
                .file_name()
                .unwrap(),
            "52656ee965204142.lua"
        );
    }

    #[test]
    fn new_registration_reveals_the_active_profile_when_returning_to_selection() {
        let scratch = Scratch::new();
        for count in [1, 7, 8, 12] {
            Profiles {
                names: (1..=count).map(|i| format!("Player{i}")).collect(),
                current: Some(0),
                observed: std::cell::RefCell::new(fs::read(scratch.0.join("profiles.txt")).ok()),
                path: scratch.0.join("profiles.txt"),
            }
            .save()
            .unwrap();
            let mut profile = scratch.load();
            profile.open_selection();
            profile.activate(0);
            profile.input("New player");
            profile.activate(0);
            assert!(profile.error.is_none());
            assert!(profile.visible && profile.name.is_none());
            assert_eq!(profile.chosen, Some(count));
            assert_eq!(profile.first, (count + 1).saturating_sub(7));
            assert_eq!(scratch.load().store.current, Some(count));
        }
    }

    #[test]
    fn new_registration_returns_to_selection_and_can_cancel_with_zero_profiles() {
        let scratch = Scratch::new();
        let mut profile = scratch.load();
        profile.input("Alice");
        profile.activate(0);
        profile.open_selection();
        profile.activate(0); // New from Player Selection.
        assert_eq!(profile.count(), 2);
        assert_eq!(profile.hit([390., 275.]), Some(1));
        profile.input("Alice");
        profile.activate(0);
        assert!(profile.prompt_pending(), "duplicate opens the Warning");
        assert!(profile.error.is_none());
        assert_eq!(profile.store.names, ["Alice"]);
        profile.activate(0); // Warning OK returns to registration.
        assert_eq!(profile.name.as_deref(), Some(""));
        profile.input("Bob");
        profile.activate(0);
        assert!(profile.error.is_none());
        assert!(profile.visible && profile.name.is_none());
        assert_eq!(profile.store.current, Some(1));
        profile.store.delete_chosen(1).unwrap();
        profile.store.delete_chosen(0).unwrap();
        profile.chosen = None;
        profile.activate(0);
        profile.back();
        assert!(profile.visible && profile.name.is_none());
        profile.activate(0);
        profile.activate(1);
        assert!(profile.visible && profile.name.is_none());
        // A new process with this empty stored list must require registration again.
        let relaunched = scratch.load();
        assert!(relaunched.visible && relaunched.name.is_some());
    }

    #[test]
    fn first_registration_duplicate_replies_preserve_startup_gate() {
        use winit::keyboard::{KeyCode, PhysicalKey};
        for key in [KeyCode::Enter, KeyCode::Backspace] {
            let scratch = Scratch::new();
            let mut profile = scratch.load();
            // Exercise discovery of a colliding name while startup entry is open.
            profile.store.names.push("Alice".into());
            profile.input("Alice");
            profile.activate(0);
            assert!(profile.prompt_pending() && profile.first_registration);
            assert_eq!(profile.generic_prompt().unwrap().title, 0x6cd);
            let mut keys = crate::desktop_quit::Keys::default();
            profile.ui_event1(keys.sample());
            keys.physical(PhysicalKey::Code(key), true, false);
            assert!(profile.ui_event1(keys.sample()));
            assert!(!profile.prompt_pending());
            assert!(profile.visible && profile.first_registration);
            let expected_name = if key == KeyCode::Enter { "" } else { "Alice" };
            assert_eq!(profile.name.as_deref(), Some(expected_name));
            assert_eq!(profile.count(), 1);
            assert_eq!(profile.hit([390., 275.]), None);
            profile.back();
            profile.activate(1);
            assert_eq!(profile.name.as_deref(), Some(expected_name));
            assert!(profile.first_registration);
            clear_name(&mut profile);
            profile.input("Bob");
            profile.activate(0);
            assert!(!profile.visible && !profile.first_registration);
            assert_eq!(profile.store.current, Some(1));
            assert_eq!(scratch.load().store.names, ["Alice", "Bob"]);
        }
    }

    #[test]
    fn first_registration_stays_open_when_profile_storage_fails() {
        let scratch = Scratch::new();
        let mut profile = scratch.load();
        fs::create_dir(scratch.0.join("profiles.txt")).unwrap();
        profile.input("Alice");
        profile.activate(0);
        assert!(profile.error.is_some());
        // Failed publication removes staging and preserves the blocking entry.
        assert!(!scratch.0.join(".openmt-write.tmp").exists());
        assert!(scratch.0.join("profiles.txt").is_dir());
        assert!(profile.visible && profile.first_registration);
        assert_eq!(profile.name.as_deref(), Some("Alice"));
        assert!(profile.store.names.is_empty());
        assert_eq!(profile.store.current, None);
        profile.back();
        assert!(profile.name.is_some());
    }

    fn profile(root: PathBuf) -> Profile {
        let (tab, glyph_map) = ui::text_field::synthetic_font();
        Profile {
            assets: Assets {
                base: vec![],
                modal: vec![],
                bounds: vec![[0.; 4]; 14],
                confirm: vec![[0.; 4]; 7],
                fonts: vec![],
                tab,
                glyph_map,
                list_fonts: vec![],
                list_tab: vec![],
                list_layout: openmt2001::frontend_list::Layout::new(
                    [198., 200., 440., 285.],
                    11.,
                    0.,
                )
                .unwrap(),
                labels: vec![],
                slider_textures: vec![],
            },
            store: Profiles {
                names: vec!["Alice".into(), "Bob".into()],
                current: Some(0),
                observed: std::cell::RefCell::new(fs::read(root.join("profiles.txt")).ok()),
                path: root.join("profiles.txt"),
            },
            visible: true,
            name: None,
            first_registration: false,
            chosen: Some(1),
            list_held: false,
            first: 0,
            error: None,
            notice: None,
            notices: Vec::new(),
            notice_keys: Default::default(),
            pointer_position: None,
            ui_tick: 0,
        }
    }
    fn strings() -> Vec<Vec<u8>> {
        let mut strings = vec![vec![]; 0x6cf];
        strings[0] = ui::text_field::synthetic_font().1;
        for (id, text) in [
            (0x663, "Forget Persona"),
            (0x664, "Yes"),
            (0x665, "No"),
            (0x666, "Shall we now forget persona %s?"),
            (0x467, "OK"),
            (0x6cd, "Caution"),
            (
                0x6ce,
                "That persona name is taken already. Choose another one or take the earlier persona off the list.",
            ),
        ] {
            strings[id] = text.bytes().map(|b| b - 32).collect();
        }
        strings
    }
    #[test]
    fn profile_list_selects_on_first_held_sample_and_keeps_selection_after_drag_off() {
        let mut profile = profile(PathBuf::from("unused"));
        profile.chosen = Some(0);
        let alice = profile.hit([210., 205.]);
        let bob = profile.hit([210., 216.]);
        assert_eq!((alice, bob), (Some(4), Some(5)));

        assert!(profile.list_mouse(true, bob));
        assert_eq!(profile.chosen, Some(1), "select before release");
        profile.pointer([210., 205.]);
        assert!(profile.list_mouse(true, alice));
        assert_eq!(profile.chosen, Some(1), "held input stays latched");
        profile.pointer([100., 100.]);
        assert!(!profile.list_mouse(false, profile.hit([100., 100.])));
        assert_eq!(profile.chosen, Some(1), "release off-list keeps Bob");
        assert_eq!(
            profile.store.current,
            Some(0),
            "OK still commits the profile"
        );

        assert!(profile.list_mouse(true, alice));
        assert_eq!(profile.chosen, Some(0), "release permits a new selection");
        assert!(profile.list_mouse(false, bob));
        assert_eq!(
            profile.chosen,
            Some(0),
            "release over another row keeps Alice"
        );
    }
    #[test]
    fn scroll_arrows_require_overflow_and_exclude_rows_tracks_and_modals() {
        let scratch = Scratch::new();
        let mut profile = profile(scratch.0.clone());
        assert!(!profile.scroll_arrow(6));
        profile.store.names = (0..12).map(|i| format!("Player{i}")).collect();
        for (p, i) in [([448., 204.], 16), ([448., 283.], 17)] {
            assert_eq!(profile.hit(p), Some(i));
            assert!(profile.scroll_arrow(i));
        }
        for i in [0, 4, 15, 18] {
            assert!(!profile.scroll_arrow(i));
        }
        profile.scroll(100);
        assert_eq!(profile.first, 5);
        profile.scroll(-100);
        assert_eq!(profile.first, 0);
        profile.name = Some(String::new());
        assert!(!profile.scroll_arrow(16));
        profile.name = None;
        profile.open_notice(super::Notice::Delete);
        assert!(!profile.scroll_arrow(17));
    }

    #[test]
    fn profile_list_mouse_excludes_buttons_scrollbar_and_modals() {
        let mut profile = profile(PathBuf::from("unused"));
        for target in [None, Some(0), Some(1), Some(2), Some(3), Some(6), Some(8)] {
            assert!(!profile.list_mouse(true, target));
            assert!(!profile.list_mouse(false, target));
            assert_eq!(profile.chosen, Some(1));
            assert!(profile.visible && profile.name.is_none());
        }
        profile.assets.bounds[5] = [198., 200., 440., 287.];
        profile.pointer([210., 250.]);
        profile.list_mouse(true, profile.hit([210., 250.]));
        profile.pointer([210., 205.]);
        profile.list_mouse(true, Some(4));
        assert_eq!(profile.chosen, Some(1), "empty list space also latches");
        profile.list_mouse(false, None);
        // A released list can acquire a new held entry. Physical leave alone cannot rearm it.
        profile.pointer([100., 100.]);
        profile.list_mouse(true, None);
        profile.list_mouse(true, Some(4));
        assert_eq!(profile.chosen, Some(0));
        profile.cancel_input();
        profile.list_mouse(true, Some(5));
        assert_eq!(profile.chosen, Some(1));
        profile.list_mouse(false, None);

        profile.activate(0); // New keeps its existing activation path.
        assert!(profile.name.is_some());
        assert!(!profile.list_mouse(true, Some(5)));
        assert!(!profile.list_mouse(false, Some(5)));
        assert_eq!(profile.chosen, Some(1));
        profile.back();
        profile.activate(1); // Delete opens a modal.
        assert!(profile.prompt_pending());
        assert!(!profile.list_mouse(true, Some(5)));
        assert!(!profile.list_mouse(false, Some(5)));
        assert_eq!(profile.chosen, Some(1));
    }
    fn text(bytes: &[u8]) -> String {
        bytes
            .iter()
            .map(|&glyph| match glyph {
                112..=175 => char::from(glyph - 112 + 0xc0),
                _ => char::from(glyph + 32),
            })
            .collect()
    }
    fn delete_prompt_text(name: &str) -> String {
        let mut profile = profile(PathBuf::from("unused"));
        profile.store.names[1] = name.into();
        profile.activate(1);
        let dialog = profile.generic_prompt().unwrap();
        text(&dialog.paragraphs(&strings()).unwrap()[0])
    }
    #[test]
    fn delete_prompt_shows_an_accented_name_through_row_0() {
        assert_eq!(
            delete_prompt_text("Ren\u{e9}e"),
            "Shall we now forget persona Ren\u{e9}e?"
        );
    }
    #[test]
    fn delete_prompt_shows_a_full_128_byte_name() {
        // Since #535 a stored name may fill the field's 128-byte cap; the
        // original passes the whole stored name (498f15).
        let name = format!("{}\u{e9}", "N".repeat(127));
        assert_eq!(name.len(), 129, "two UTF-8 bytes, one code-page byte");
        assert_eq!(
            delete_prompt_text(&name),
            format!("Shall we now forget persona {name}?")
        );
    }
    #[test]
    fn all_space_name_registers_and_names_compare_exactly() {
        let scratch = Scratch::new();
        let root = scratch.0.clone();
        let mut profile = profile(root.clone());
        // 495ed0 refuses only an empty name, and 498580 compares names byte
        // for byte, so `bob` is a different player from `Bob`.
        for name in ["   ", "bob"] {
            profile.activate(0);
            profile.input(name);
            profile.activate(0);
            assert!(profile.error.is_none(), "{name:?}: {:?}", profile.error);
            assert!(!profile.prompt_pending(), "{name:?} is not a duplicate");
        }
        assert_eq!(profile.store.names, ["Alice", "Bob", "   ", "bob"]);
        let reloaded = Profiles::load(root.clone()).unwrap();
        assert_eq!(reloaded.names, profile.store.names);
    }
    #[test]
    fn duplicate_warning_restores_empty_entry_and_keeps_modal_frame_faded() {
        let mut profile = profile(PathBuf::from("unused"));
        let strings = strings();
        profile.activate(0);
        profile.input("Alice");
        profile.activate(0);
        assert!(profile.error.is_none());
        let dialog = profile.generic_prompt().unwrap();
        assert_eq!(text(&dialog.title_text(&strings).unwrap()), "Caution");
        assert_eq!(
            text(&dialog.paragraphs(&strings).unwrap()[0]),
            "That persona name is taken already. Choose another one or take the earlier persona off the list."
        );
        assert_eq!(
            (dialog.buttons, dialog.button_count, dialog.timeout),
            ([0x467, 0], 1, false)
        );
        profile.input("ignored");
        profile.erase();
        profile.back();
        assert_eq!(profile.name.as_deref(), Some("Alice"));
        let mut fade = crate::modal_frame::Fade::default();
        for _ in 0..26 {
            fade.advance(profile.modal_open());
        }
        assert_eq!(fade.alpha(), 125);
        // Out-of-range replies cannot dismiss the warning.
        profile.activate(2);
        assert!(profile.prompt_pending());
        profile.activate(0);
        assert!(!profile.prompt_pending());
        assert!(profile.visible && profile.modal_open());
        assert!(!fade.advance(profile.modal_open()));
        assert_eq!(profile.name.as_deref(), Some(""));
        profile.input("Alicia");
        assert_eq!(profile.name.as_deref(), Some("Alicia"));
        assert_eq!(profile.store.names, ["Alice", "Bob"]);
    }
    #[test]
    fn duplicate_warning_ok_clears_and_focuses_entry_by_mouse_and_keyboard() {
        use winit::keyboard::{KeyCode, PhysicalKey};
        for first_registration in [false, true] {
            for keyboard in [false, true] {
                let scratch = Scratch::new();
                let mut profile = scratch.load();
                if first_registration {
                    // Match a name discovered while startup entry is open.
                    profile.store.names.push("Alice".into());
                } else {
                    profile.input("Alice");
                    profile.activate(0);
                    profile.open_selection();
                    profile.activate(0);
                }
                profile.input("Alice");
                assert_eq!(profile.hit([250., 275.]), Some(0));
                profile.activate(0);
                assert!(profile.prompt_pending());
                if keyboard {
                    let mut keys = crate::desktop_quit::Keys::default();
                    profile.ui_event1(keys.sample());
                    keys.physical(PhysicalKey::Code(KeyCode::Enter), true, false);
                    assert!(profile.ui_event1(keys.sample()));
                } else {
                    profile.prompt_mouse(true, Some(0));
                    assert!(profile.prompt_mouse(false, Some(0)));
                }
                assert!(!profile.prompt_pending());
                assert!(profile.visible && profile.caret_pulses());
                assert_eq!(profile.first_registration, first_registration);
                assert_eq!(profile.name.as_deref(), Some(""));
                assert!(!profile.modal_button_enabled(0));
                assert_eq!(profile.hit([250., 275.]), None);
                profile.activate(0); // Empty Return cannot resubmit the duplicate.
                assert!(!profile.prompt_pending());
                assert_eq!(profile.store.names, ["Alice"]);
                profile.input("Bob"); // Focus accepts typing without another click.
                assert_eq!(profile.name.as_deref(), Some("Bob"));
                assert_eq!(profile.hit([250., 275.]), Some(0));
            }
        }
    }
    #[test]
    fn warning_backspace_matches_original_nonzero_reply() {
        use winit::keyboard::{KeyCode, PhysicalKey};
        let mut profile = profile(PathBuf::from("unused"));
        let mut keys = crate::desktop_quit::Keys::default();
        profile.activate(0);
        profile.input("Alice");
        profile.activate(0);
        profile.ui_event1(keys.sample());
        keys.physical(PhysicalKey::Code(KeyCode::Backspace), true, false);
        assert!(profile.ui_event1(keys.sample()));
        assert!(!profile.prompt_pending() && profile.name.is_none() && profile.visible);
        assert_eq!(profile.store.names, ["Alice", "Bob"]);
    }
    #[test]
    fn delete_prompt_mouse_and_original_key_replies_share_completion() {
        use winit::keyboard::{KeyCode, PhysicalKey};
        let scratch = Scratch::new();
        let root = scratch.0.clone();
        let mut profile = profile(root.clone());
        let mut keys = crate::desktop_quit::Keys::default();
        profile.activate(1);
        let dialog = profile.generic_prompt().unwrap();
        assert_eq!(
            text(&dialog.title_text(&strings()).unwrap()),
            "Forget Persona"
        );
        assert_eq!(
            text(&dialog.paragraphs(&strings()).unwrap()[0]),
            "Shall we now forget persona Bob?"
        );
        assert_eq!(
            (dialog.buttons, dialog.button_count, dialog.timeout),
            ([0x664, 0x665], 2, false)
        );
        let mut fade = crate::modal_frame::Fade::default();
        fade.advance(profile.modal_open());
        assert_eq!(fade.alpha(), 250);
        profile.activate(4);
        assert!(profile.prompt_pending());
        profile.ui_event1(keys.sample());
        keys.physical(PhysicalKey::Code(KeyCode::Backspace), true, false);
        assert!(profile.ui_event1(keys.sample()));
        assert!(!profile.prompt_pending());
        assert_eq!(profile.chosen, Some(1));
        assert_eq!(profile.store.names, ["Alice", "Bob"]);
        profile.activate(1);
        assert!(!profile.prompt_mouse(true, Some(1)));
        assert!(profile.prompt_mouse(false, Some(1)));
        assert_eq!(profile.store.names, ["Alice", "Bob"]);
        profile.activate(1);
        profile.ui_event1(keys.sample());
        keys.physical(PhysicalKey::Code(KeyCode::Enter), true, false);
        assert!(profile.ui_event1(keys.sample()));
        assert_eq!(profile.store.names, ["Alice"]);
        assert_eq!(profile.store.current, Some(0));
        assert_eq!(profile.chosen, Some(0));
        assert_eq!(Profiles::load(root.clone()).unwrap().names, ["Alice"]);
        profile.chosen = Some(0);
        profile.activate(1);
        profile.prompt_mouse(true, Some(0));
        profile.prompt_mouse(false, Some(0));
        assert!(profile.store.names.is_empty());
        assert!(!profile.modal_open());
    }
    #[test]
    #[ignore = "requires original v1.4 language resources"]
    fn original_profile_dialog_strings_match_verified_call_sites() {
        let offsets = fs::read(openmt2001::fixtures::path("LANGUAGE_OFF")).unwrap();
        let bytes = fs::read(openmt2001::fixtures::path("LANGUAGE_BIN")).unwrap();
        let mut at = 0;
        let rows = offsets
            .as_chunks::<2>()
            .0
            .iter()
            .map(|n| {
                let end = at + usize::from(u16::from_le_bytes(*n));
                let row = bytes[at..end].to_vec();
                at = end;
                row
            })
            .collect::<Vec<_>>();
        for id in [0x663, 0x664, 0x665, 0x666, 0x467, 0x6cd, 0x6ce] {
            assert!(!rows[id].is_empty(), "language ID {id:x} is empty");
        }
        let mut profile = profile(PathBuf::from("unused"));
        profile.open_notice(super::Notice::Delete);
        let delete = profile.generic_prompt().unwrap();
        assert_eq!(
            (
                delete.title,
                delete.body,
                delete.buttons,
                delete.button_count
            ),
            (0x663, 0x666, [0x664, 0x665], 2)
        );
        assert_eq!(delete.title_text(&rows).unwrap(), rows[0x663]);
        let marker = [b'%' - 32, b's' - 32];
        let at = rows[0x666]
            .windows(2)
            .position(|pair| pair == marker)
            .expect("delete prompt row 0x666 missing %s placeholder");
        let mut expected_delete = Vec::new();
        expected_delete.extend_from_slice(&rows[0x666][..at]);
        expected_delete.extend(openmt2001::prompt_format::map_text_lossy(b"Bob", &rows[0]));
        expected_delete.extend_from_slice(&rows[0x666][at + 2..]);
        assert_eq!(delete.paragraphs(&rows).unwrap(), vec![expected_delete]);
        assert_ne!(rows[0x664], rows[0x665]);

        profile.open_notice(super::Notice::Duplicate);
        let duplicate = profile.generic_prompt().unwrap();
        assert_eq!(
            (
                duplicate.title,
                duplicate.body,
                duplicate.buttons,
                duplicate.button_count,
            ),
            (0x6cd, 0x6ce, [0x467, 0], 1)
        );
        assert_eq!(duplicate.title_text(&rows).unwrap(), rows[0x6cd]);
        assert_eq!(
            duplicate.paragraphs(&rows).unwrap(),
            vec![rows[0x6ce].clone()]
        );
    }

    #[test]
    fn deleting_a_different_profile_preserves_and_reindexes_the_active_one() {
        let scratch = Scratch::new();
        let root = scratch.0.clone();
        let mut store = Profiles {
            names: vec!["Alice".into(), "Bob".into(), "Carol".into()],
            current: Some(0),
            observed: std::cell::RefCell::new(fs::read(root.join("profiles.txt")).ok()),
            path: root.join("profiles.txt"),
        };
        store.delete_chosen(1).unwrap();
        assert_eq!(store.names, ["Alice", "Carol"]);
        assert_eq!(
            store.current,
            Some(0),
            "deleting Bob must keep active Alice"
        );
        store.current = Some(1);
        store.delete_chosen(0).unwrap();
        assert_eq!(store.names, ["Carol"]);
        assert_eq!(
            store.current,
            Some(0),
            "deleting an earlier row reindexes active Carol"
        );
        store.delete_chosen(0).unwrap();
        assert!(store.current.is_none());
    }

    #[test]
    fn profile_generic_actions_exclude_rows_and_disabled_controls() {
        assert!(action_button_enabled(false, false, 0));
        assert!(!action_button_enabled(false, false, 1));
        assert!(!action_button_enabled(false, false, 2));
        assert!(!action_button_enabled(false, false, 3));
        assert!(action_button_enabled(true, false, 1));
        assert!(action_button_enabled(true, false, 2));
        assert!(action_button_enabled(true, false, 3));
        assert!(!action_button_enabled(true, false, 4));
        assert!(!action_button_enabled(true, true, 0));
    }
    #[test]
    fn profile_scrollbar_hits_and_moves_without_selecting_a_hidden_row() {
        let mut bounds = vec![[0.; 4]; 14];
        bounds[5] = [198., 200., 440., 287.];
        let (tab, glyph_map) = ui::text_field::synthetic_font();
        let mut profile = Profile {
            assets: Assets {
                base: vec![],
                modal: vec![],
                bounds,
                confirm: vec![],
                fonts: vec![],
                tab,
                glyph_map,
                list_fonts: vec![],
                list_tab: vec![],
                list_layout: openmt2001::frontend_list::Layout::new(
                    [198., 200., 440., 285.],
                    11.,
                    0.,
                )
                .unwrap(),
                labels: vec![],
                slider_textures: vec![],
            },
            store: Profiles {
                names: (0..9).map(|i| format!("Player {i}")).collect(),
                current: None,
                observed: std::cell::RefCell::new(
                    fs::read(PathBuf::from("unused/profiles.txt")).ok(),
                ),
                path: PathBuf::from("unused/profiles.txt"),
            },
            visible: true,
            name: None,
            first_registration: false,
            chosen: None,
            list_held: false,
            first: 0,
            error: None,
            notice: None,
            notices: Vec::new(),
            notice_keys: Default::default(),
            pointer_position: None,
            ui_tick: 0,
        };
        let base = 4 + profile.store.names.len();
        assert_eq!(profile.hit([448., 279.]), Some(base + 1));
        profile.reveal(base + 1);
        assert_eq!(profile.first, 0);
        profile.activate(base + 1);
        assert_eq!(profile.first, 1);
        profile.pointer([448., 260.]);
        assert_eq!(profile.hit([448., 260.]), Some(base + 2));
        profile.activate(base + 2);
        assert!(profile.first >= 1 && profile.first <= 2);
        let before_up = profile.first;
        profile.activate(base);
        assert_eq!(profile.first, before_up - 1);
        assert!(profile.drag_track(Some(base + 2), [448., 999.]));
        assert_eq!(profile.first, 2);
        assert!(profile.drag_track(Some(base + 2), [448., -100.]));
        assert_eq!(profile.first, 0);
        profile.store.names.truncate(1);
        assert_eq!(profile.hit([448., 279.]), None);
    }

    #[test]
    #[ignore = "requires original v1.4 Profile slider fixture"]
    fn profile_scrollbar_matches_original_constructor() {
        let path = openmt2001::fixtures::path("NATIVE_PROFILE_SCROLLBAR");
        let bytes = std::fs::read(path).unwrap();
        assert_eq!(&bytes[..8], b"MTPRSL01");
        let mut at = 8;
        let mut u32_at = || {
            let value = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            at += 4;
            value
        };
        assert_eq!(u32_at(), 0x037f);
        assert_eq!(u32_at(), 5);
        let source_bounds: [f32; 4] = std::array::from_fn(|_| f32::from_bits(u32_at()));
        assert_eq!(source_bounds[2].trunc(), PROFILE_SCROLL[0]);
        let args: [u32; 5] = std::array::from_fn(|_| u32_at());
        assert_eq!(args, [6, 440, 200, 87, 1]);
        let outer: [f32; 4] = std::array::from_fn(|_| f32::from_bits(u32_at()));
        let track: [f32; 5] = std::array::from_fn(|_| f32::from_bits(u32_at()));
        assert_eq!(outer, ui::slider_track(PROFILE_SCROLL, true));
        assert_eq!(track[..4], outer);
        for (part, texture) in [105, 93].into_iter().enumerate() {
            assert_eq!(u32_at(), texture);
            let arrow: [f32; 4] = std::array::from_fn(|_| f32::from_bits(u32_at()));
            assert_eq!(arrow, ui::slider_arrows(PROFILE_SCROLL, true)[part]);
        }
        assert_eq!(at, bytes.len());
    }

    #[test]
    #[cfg(feature = "capture")]
    #[ignore = "requires original v1.4 inputs and an offscreen graphics device"]
    fn capture_original_profile_scrollbar() {
        use openmt2001::{
            flyby::CameraSample,
            render::Renderer,
            render_scene::{self, OriginalAssets, Request, Source},
        };
        let read = |name| fs::read(openmt2001::fixtures::path(name)).unwrap();
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index =
            openmt2001::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let executable = openmt2001::fixtures::path("EXE");
        let language = executable
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("US/language/usa");
        let installer = openmt2001::fixtures::path("PARAMETERS")
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let offsets = fs::read(language.join("tycoon.off")).unwrap();
        let glyphs = fs::read(language.join("tycoon.bin")).unwrap();
        let mut at = 0usize;
        let rows = offsets
            .as_chunks::<2>()
            .0
            .iter()
            .map(|length| {
                let end = at + u16::from_le_bytes(*length) as usize;
                let row = &glyphs[at..end];
                at = end;
                row
            })
            .collect::<Vec<_>>();
        let strings = crate::tooltip::localized_strings(&installer, &rows).unwrap();
        let refs = strings.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let scratch = Scratch::new();
        let root = scratch.0.clone();
        let mut profile = Profile::load(&index, &archive, &installer, &refs, root.clone()).unwrap();
        profile.store.names = vec!["Justin".into()];
        profile.store.current = Some(0);
        profile.open_selection();
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let build_file = read("OPENMT2001_BUILD_FILE");
        let suncols = read("OPENMT2001_SUNCOLS");
        let map = read("OPENMT2001_INTRO_MAP");
        let exe = read("OPENMT2001_EXE");
        let scene = render_scene::assemble(Request {
            build_file: &build_file,
            source: Source::Map(std::str::from_utf8(&map).unwrap()),
            original: Some(OriginalAssets {
                executable: &exe,
                directory: &directory,
                archive: &archive,
            }),
            suncols: Some(&suncols),
            phase: Some(12),
            camera: Some(CameraSample {
                eye: openmt2001::gameplay_values::camera::WORLD_RESET_EYE,
                target: openmt2001::gameplay_values::camera::WORLD_RESET_TARGET,
                up: [0., 1., 0.],
                vertical_fov: openmt2001::gameplay_values::camera::MENU_VERTICAL_FOV,
            }),
            width: crate::frame_target::LOGICAL_SIZE[0],
            height: crate::frame_target::LOGICAL_SIZE[1],
            animated: true,
        })
        .unwrap();
        let panel = profile.draw(&renderer, None, false, 255).unwrap();
        crate::capture_test::capture_scene_overlays(
            &renderer,
            &scene,
            &[&panel],
            "frontend/profile-scrollbar-city.png",
        );
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Profile {
    pub fn routing_test_fixture(root: &std::path::Path, names: Vec<String>) -> Self {
        let (tab, glyph_map) = (ui::synthetic_text_font(8, 12), (0..95).collect());
        let mut confirm = vec![[0.; 4]; 7];
        confirm[4] = [200., 265., 300., 290.];
        confirm[6] = [340., 265., 440., 290.];
        let mut bounds = vec![[0.; 4]; 14];
        bounds[5] = [198., 200., 440., 250.];
        for (i, part) in [11, 10, 13, 12].into_iter().enumerate() {
            bounds[part] = [50. + i as f32 * 100., 350., 130. + i as f32 * 100., 380.];
        }
        Self::from_store(
            Assets {
                base: vec![],
                modal: vec![],
                bounds,
                confirm,
                fonts: vec![],
                tab,
                glyph_map,
                list_fonts: vec![],
                list_tab: vec![],
                list_layout: openmt2001::frontend_list::Layout::new(
                    [198., 200., 440., 250.],
                    11.,
                    0.,
                )
                .unwrap(),
                labels: vec![],
                slider_textures: vec![],
            },
            Profiles {
                current: (!names.is_empty()).then_some(0),
                names,
                observed: std::cell::RefCell::new(fs::read(root.join("profiles.txt")).ok()),
                path: root.join("profiles.txt"),
            },
        )
    }
}

#[cfg(test)]
mod damaged_file_tests {
    use super::*;
    use openmt2001::user_files::Kept;

    /// A scratch folder that removes itself, whatever the test did to its
    /// permissions.
    struct Folder(PathBuf);
    impl Folder {
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fn open_up(path: &Path) {
                    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
                    if let Ok(entries) = fs::read_dir(path) {
                        for entry in entries.flatten() {
                            if entry.path().is_dir() {
                                open_up(&entry.path());
                            }
                        }
                    }
                }
                open_up(&self.0);
            }
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn folder() -> Folder {
        Folder(openmt2001::fixtures::unique_scratch(
            "PROFILE_DAMAGED_TESTS",
        ))
    }
    fn open(root: &Path) -> Profile {
        let (store, notices) = Profiles::load_or_recover(root.to_path_buf());
        let mut profile = Profile::from_store(tests::synthetic_assets(), store);
        profile.notices = notices;
        profile
    }
    fn valid_index(root: &Path) -> Vec<u8> {
        let mut profile = open(root);
        profile.input("Cedar");
        profile.activate(0);
        fs::read(root.join("profiles.txt")).unwrap()
    }

    /// The list with its checksum changed. The checksum covers a revision made
    /// of the process id and a timestamp, so it differs on every run: writing
    /// fixed characters over its end left the list valid about once in 256 runs
    /// (the same two characters already stood there). The last digit is changed
    /// to a different one, so the result is never a valid list.
    fn wrong_checksum(sample: &[u8]) -> Vec<u8> {
        let mut damaged = sample.to_vec();
        let digit = damaged.len() - 2; // the line ends with the digit and a newline
        damaged[digit] = if damaged[digit] == b'0' { b'1' } else { b'0' };
        damaged
    }

    #[test]
    fn a_wrong_checksum_is_never_a_valid_player_list() {
        // The old fixed-character damage was a no-op in about 1 of 256 lists.
        let mut changed_digit = 0;
        for _ in 0..100 {
            let root = folder();
            let sample = valid_index(root.path());
            let damaged = wrong_checksum(&sample);
            assert_ne!(damaged, sample);
            assert_eq!(damaged.len(), sample.len());
            changed_digit +=
                usize::from(damaged.iter().zip(&sample).filter(|(a, b)| a != b).count() == 1);
        }
        assert_eq!(changed_digit, 100, "exactly one digit differs every time");
        let root = folder();
        let damaged = wrong_checksum(&valid_index(root.path()));
        fs::write(root.path().join("profiles.txt"), damaged).unwrap();
        assert_eq!(open(root.path()).notices.len(), 1);
    }

    /// Every way the player list can be damaged: the player is told which file,
    /// what became of it and what to do, lands on Registration, can register,
    /// and the damaged file is still there under its own name.
    #[test]
    fn a_damaged_player_list_is_kept_and_registration_opens() {
        let sample = valid_index(folder().path());
        let lines: Vec<&[u8]> = sample.split_inclusive(|b| *b == b'\n').collect();
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("garbage", [0, 255, 7, 1, 200, 10, 0, 90, 3].to_vec()),
            ("empty", Vec::new()),
            ("truncated", lines[..3].concat()),
            ("checksum", wrong_checksum(&sample)),
            (
                "old header",
                sample
                    .iter()
                    .map(|b| if *b == b'2' { b'9' } else { *b })
                    .collect(),
            ),
        ];
        for (what, bytes) in cases {
            let root = folder();
            fs::write(root.path().join("profiles.txt"), &bytes).unwrap();
            let mut profile = open(root.path());
            assert_eq!(profile.notices.len(), 1, "{what}");
            let notice = &profile.notices[0];
            assert!(notice.contains("profiles.txt"), "{what}: {notice}");
            assert!(notice.contains("profiles.txt.damaged"), "{what}: {notice}");
            assert!(
                notice.contains("Register your name again"),
                "{what}: {notice}"
            );
            assert!(notice.is_ascii() && notice.len() < 400, "{what}: {notice}");
            // A usable screen: first registration, no exit.
            assert!(profile.visible && profile.first_registration, "{what}");
            assert!(!root.path().join("profiles.txt").exists(), "{what}");
            assert_eq!(
                fs::read(root.path().join("profiles.txt.damaged")).unwrap(),
                bytes,
                "{what}"
            );
            profile.input("Alice");
            profile.activate(0);
            assert!(profile.error.is_none(), "{what}: {:?}", profile.error);
            assert!(!profile.visible, "{what}");
            // The next start reads the new list and says nothing.
            let again = open(root.path());
            assert!(again.notices.is_empty(), "{what}: {:?}", again.notices);
            assert_eq!(again.store.names, ["Alice"], "{what}");
            assert_eq!(
                fs::read(root.path().join("profiles.txt.damaged")).unwrap(),
                bytes,
                "{what}: the kept copy is untouched"
            );
        }
    }

    #[test]
    fn a_player_list_that_is_a_folder_is_moved_aside() {
        let root = folder();
        fs::create_dir(root.path().join("profiles.txt")).unwrap();
        fs::write(root.path().join("profiles.txt/inner"), b"x").unwrap();
        let profile = open(root.path());
        assert!(profile.notices[0].contains("profiles.txt.damaged"));
        assert!(root.path().join("profiles.txt.damaged/inner").exists());
        assert!(profile.visible && profile.first_registration);
    }

    #[cfg(unix)]
    #[test]
    fn a_player_list_without_permission_is_kept_and_not_read() {
        use std::os::unix::fs::PermissionsExt;
        let root = folder();
        let file = root.path().join("profiles.txt");
        fs::write(&file, valid_index(folder().path())).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o0)).unwrap();
        if fs::read(&file).is_ok() {
            return; // running as a user that ignores permissions
        }
        let profile = open(root.path());
        assert_eq!(profile.notices.len(), 1);
        assert!(profile.notices[0].contains("profiles.txt.damaged"));
        assert!(profile.visible && profile.first_registration);
        assert!(root.path().join("profiles.txt.damaged").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_player_list_that_cannot_be_moved_is_never_written_over() {
        use std::os::unix::fs::PermissionsExt;
        let root = folder();
        let file = root.path().join("profiles.txt");
        fs::write(&file, b"garbage").unwrap();
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o500)).unwrap();
        let writable = fs::write(root.path().join("probe"), b"x").is_ok();
        let mut profile = open(root.path());
        if !writable {
            assert!(profile.notices[0].contains("could not be moved aside"));
            profile.input("Alice");
            profile.activate(0);
            assert!(profile.error.is_some());
            assert!(profile.visible, "registration stays open");
            assert_eq!(fs::read(&file).unwrap(), b"garbage");
        }
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn a_player_folder_that_is_a_file_is_moved_aside_with_a_notice() {
        let root = folder();
        for (name, _) in openmt2001::user_files::MANAGED_FOLDERS {
            fs::write(root.path().join(name), b"not a folder").unwrap();
        }
        let notices = Profiles::load_or_recover(root.path().to_path_buf()).1;
        // Three are named; the rest are counted.
        assert_eq!(notices.len(), 4, "{notices:?}");
        assert!(notices[0].contains("campaign") && notices[0].contains("campaign.damaged"));
        assert!(notices[3].contains("3 more"), "{}", notices[3]);
        for (name, _) in openmt2001::user_files::MANAGED_FOLDERS {
            assert_eq!(
                fs::read(root.path().join(format!("{name}.damaged"))).unwrap(),
                b"not a folder"
            );
            assert!(!root.path().join(name).exists());
        }
        // The engine's own check passes, and the folders are made again when
        // something is saved.
        openmt2001::durable_write::source_paths::check_profile(root.path()).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_player_folder_without_permission_is_named_and_left_alone() {
        use std::os::unix::fs::PermissionsExt;
        let root = folder();
        let player = root.path().join("profiles/4162");
        fs::create_dir_all(player.join("saves")).unwrap();
        fs::set_permissions(&player, fs::Permissions::from_mode(0o0)).unwrap();
        if fs::read_dir(&player).is_ok() {
            return;
        }
        // The engine's own start check no longer ends the start.
        openmt2001::durable_write::source_paths::check_profile(root.path()).unwrap();
        let notices = Profiles::load_or_recover(root.path().to_path_buf()).1;
        fs::set_permissions(&player, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(notices.len(), 1, "{notices:?}");
        assert!(notices[0].contains("profiles/4162"), "{}", notices[0]);
        assert!(notices[0].contains("Nothing was changed"), "{}", notices[0]);
        assert!(player.join("saves").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_player_list_that_cannot_be_written_says_so_in_one_line() {
        use std::os::unix::fs::PermissionsExt;
        let root = folder();
        let mut profile = open(root.path());
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o500)).unwrap();
        let writable = fs::write(root.path().join("probe"), b"x").is_ok();
        profile.input("Alice");
        profile.activate(0);
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        if !writable {
            let line = profile.error.clone().expect("a message");
            assert!(line.contains("not saved"), "{line}");
            assert!(
                line.contains("permission") || line.contains("read-only"),
                "{line}"
            );
            assert!(
                line.len() <= 60,
                "{line}: it must fit the line Registration draws"
            );
            assert!(
                profile.visible && profile.first_registration,
                "registration stays open"
            );
            assert!(!root.path().join("profiles.txt").exists());
        }
    }

    #[test]
    fn an_unusable_list_says_it_could_not_be_moved_in_its_own_words() {
        let text = openmt2001::user_files::player_list_damaged(
            Path::new("a/profiles.txt"),
            &Kept::InPlace,
        );
        assert!(text.contains("could not be moved aside"));
    }
}
