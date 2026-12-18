//! Original load panel for original imports and V2 retained-session saves.
//! 493f90 supplies buttons; 494100 supplies labels; 494760 reads tag2000 metadata.
use crate::ui::{self, Surface};
use openmt2001::content_path::ContentPath as _;
use openmt2001::{
    archive::ArchiveIndex,
    render::{PreparedScene, Renderer},
    texture::TextureSet,
};
use std::{fs, path::PathBuf, time::SystemTime};

#[path = "load/refusal.rs"]
pub(crate) mod refusal;
pub(crate) use refusal::Failure;
// The level text helpers are library code (#99).
pub(crate) use openmt2001::level_text::{LevelTextCatalog, ascii, level_labels, wrap_lines};

// 4945c6 / 497153 use BACKING3 (region 8), below the title,
// after restoring the 25 units removed from the list viewport.
const LIST_SCROLL: [f32; 4] = [303., 95., 319., 382.];
const INFO_SCROLL: [f32; 4] = [588., 287., 604., 378.];

struct Entry {
    path: PathBuf,
    /// The file's stem, drawn as code-page bytes through language row 0.
    name: String,
    metadata: Result<[u32; 4], String>,
    modified: Option<SystemTime>,
    /// Only a validated slot in this V2 profile may be removed here.
    writable_id: Option<String>,
}
impl Entry {
    fn read(
        path: PathBuf,
        name: String,
        modified: Option<SystemTime>,
        writable_id: Option<String>,
    ) -> Self {
        let metadata = (|| {
            let bytes =
                fs::read(&path).map_err(|e| openmt2001::stall::name_file(&path, e).to_string())?;
            openmt2001::save::read_level_metadata(&bytes)
        })();
        Self {
            path,
            name,
            metadata,
            modified,
            writable_id,
        }
    }
}

pub struct Load {
    base: Vec<Surface>,
    bounds: Vec<[f32; 4]>,
    fonts: Vec<Surface>,
    tab: Vec<u8>,
    list_fonts: Vec<Surface>,
    list_layout: openmt2001::frontend_list::Layout,
    info_layout: openmt2001::frontend_list::Layout,
    list_tab: Vec<u8>,
    description_fonts: Vec<Surface>,
    description_tab: Vec<u8>,
    slider_textures: Vec<Surface>,
    title_fonts: Vec<Surface>,
    title_tab: Vec<u8>,
    strings: Vec<Vec<u8>>,
    level_text: LevelTextCatalog,
    directories: Vec<PathBuf>,
    app_root: PathBuf,
    import_directory: PathBuf,
    campaign_filename: Option<String>,
    profile_root: PathBuf,
    entries: Vec<Entry>,
    chosen: Option<usize>,
    first: usize,
    description_first: usize,
    over_description: bool,
    pointer_position: Option<[f32; 2]>,
    pub ui_tick: u32,
    pub visible: bool,
    pub busy: bool,
    pub request: Option<PathBuf>,
    /// Notices about the player's saves folders, for the window to show.
    pub notices: Vec<String>,
    /// The last engine-side failure. The original has no status line on this
    /// panel, so it is logged rather than drawn.
    pub message: Option<String>,
    delete_confirmation: Option<String>,
    refusal_messages: refusal::Messages,
    refusal_prompt: Option<crate::prompt::Request>,
    prompt_keys: crate::desktop_quit::Modal,
}
impl Load {
    pub fn hover_pulses(&self, hovered: Option<usize>) -> bool {
        self.visible
            && hovered
                .and_then(|i| i.checked_sub(3))
                .is_some_and(|row| row < self.entries.len() && self.chosen != Some(row))
    }

    /// Glyphs for a save name in `tab`'s font, mapped through language row 0
    /// as the Save list does, so é draws rather than `?`.
    fn name_glyphs(&self, tab: &[u8], name: &str) -> Vec<u8> {
        ui::text_field::FieldFont {
            tab,
            map: self.strings.first().map_or(&[], Vec::as_slice),
        }
        .glyphs(name)
    }
    pub(crate) fn apply_board(
        &mut self,
        board: &openmt2001::packed_language::PackedLanguage,
    ) -> Result<(), String> {
        crate::board_selection::overlay(&mut self.strings, board)
    }

    pub fn new(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &std::path::Path,
        strings: &[&[u8]],
        directory: PathBuf,
        profile_root: PathBuf,
        image: &openmt2001::pe::PeImage<'_>,
    ) -> Result<Self, String> {
        let payload = |name: &str| -> Result<&[u8], String> {
            let e = index
                .find(name)
                .ok_or_else(|| format!("missing load asset {name}"))?;
            archive
                .get(e.offset as usize..(e.offset + e.length) as usize)
                .ok_or("load asset range".into())
        };
        let (base, bounds) = ui::panel_base(
            index,
            archive,
            "gamedata2\\brand_new_panels\\load_menu_V2.tm",
            &[0, 1, 2, 3, 4, 5, 7],
        )?;
        let textures = TextureSet::parse(payload("gamedata2\\font640\\textures.gtd")?)
            .map_err(|e| e.to_string())?;
        let generic = TextureSet::parse(payload("gamedata2\\GenericTextures640\\textures.gtd")?)
            .map_err(|e| e.to_string())?;
        let mut slider_textures = vec![Surface::solid(); 109];
        for first in [105, 93] {
            for state in 0..4 {
                slider_textures[first + state] = Surface::from_cached_texture(
                    generic
                        .textures
                        .get(first + state)
                        .ok_or("original Load scrollbar arrow missing")?,
                );
            }
        }
        // 493f90 selects font3 with a two-unit gap and three-unit inset.
        let list_tab = fs::read(installer.content_join("Standard/fonts/tahoma10bldnoantip.tab"))
            .map_err(|e| e.to_string())?;
        let mut list_bounds = bounds[8];
        list_bounds[3] -= 25.;
        list_bounds[2] -= 16.;
        // 4940f0's list and info primary payloads use horizontal0/vertical3.
        let list_layout = openmt2001::frontend_list::Layout::from_font_with_insets(
            list_bounds,
            &list_tab,
            [0., 3.],
        )?;
        let description_tab =
            fs::read(installer.content_join("Standard/fonts/tahoma11noantip.tab"))
                .map_err(|e| e.to_string())?;
        let mut info_bounds = bounds[21];
        info_bounds[2] -= 16.;
        let info_layout = openmt2001::frontend_list::Layout::from_font_with_insets(
            info_bounds,
            &description_tab,
            [0., 3.],
        )?;
        Ok(Self {
            base,
            bounds,
            list_fonts: textures.textures[6..8]
                .iter()
                .map(Surface::from_cached_texture)
                .collect(),
            list_layout,
            info_layout,
            list_tab,
            fonts: textures.textures[2..4]
                .iter()
                .map(Surface::from_cached_texture)
                .collect(),
            tab: fs::read(installer.content_join("Standard/fonts/tahoma12bldnoantip.tab"))
                .map_err(|e| e.to_string())?,
            description_fonts: textures.textures[4..6]
                .iter()
                .map(Surface::from_cached_texture)
                .collect(),
            description_tab,
            slider_textures,
            title_fonts: textures.textures[8..10]
                .iter()
                .map(Surface::from_cached_texture)
                .collect(),
            title_tab: fs::read(installer.content_join("Standard/fonts/coppgoth23p.tab"))
                .map_err(|e| e.to_string())?,
            strings: strings.iter().map(|s| s.to_vec()).collect(),
            level_text: LevelTextCatalog::default(),
            directories: vec![directory.clone()],
            app_root: profile_root.clone(),
            import_directory: directory,
            campaign_filename: None,
            profile_root: profile_root.join("profiles").join("_unselected"),
            entries: vec![],
            chosen: None,
            first: 0,
            description_first: 0,
            over_description: false,
            pointer_position: None,
            ui_tick: 0,
            visible: false,
            busy: false,
            request: None,
            notices: Vec::new(),
            message: None,
            delete_confirmation: None,
            refusal_messages: refusal::Messages::from_original(image)?,
            refusal_prompt: None,
            prompt_keys: Default::default(),
        })
    }
    /// Retain registered metadata using this panel's active language glyphs.
    pub fn set_level_catalog(&mut self, catalog: &openmt2001::level_catalog::Catalog) {
        self.level_text = LevelTextCatalog::new(catalog, &self.strings);
        self.description_first = 0;
    }
    /// Called when opening Load, since the selected profile can change after
    /// the menu assets were constructed.
    pub fn select_profile(&mut self, name: Option<&[u8]>) {
        self.campaign_filename = name.map(|name| {
            crate::campaign_store::profile_path(&self.app_root, name)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        });
        self.profile_root = name.map_or_else(
            || self.app_root.join("profiles").join("_unselected"),
            |name| crate::save_menu::selected_profile_root(&self.app_root, name),
        );
        self.directories = vec![
            self.profile_root.join("saves"),
            // Native 0x494ac0 enumerates saves directly inside this profile.
            self.profile_root.clone(),
            self.profile_root.join("imports"),
            self.app_root.join("saves"),
        ];
        self.directories.push(self.import_directory.clone());
    }
    fn directory_visible(&self, directory: &std::path::Path) -> bool {
        let resolved =
            |path: &std::path::Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let imports = resolved(directory);
        let profiles = resolved(&self.app_root.join("profiles"));
        let selected = resolved(&self.profile_root);
        let profile_owned = imports
            .strip_prefix(&profiles)
            .ok()
            .and_then(|relative| relative.components().next())
            .is_some_and(|owner| {
                crate::save_menu::progress_for_profile_root(
                    &self.app_root,
                    &self.app_root.join("profiles").join(owner.as_os_str()),
                )
                .is_some()
            });
        // The global --save-dir has no ownership mapping and deliberately stays
        // shared and read-only. Only a directory inside a known encoded profile
        // follows its owner; resolve aliases before deciding which profile owns it.
        !profile_owned || imports.starts_with(selected)
    }
    pub fn open(&mut self) {
        self.visible = true;
        self.busy = false;
        self.request = None;
        self.message = None;
        self.delete_confirmation = None;
        self.refusal_prompt = None;
        self.prompt_keys = Default::default();
        self.notices.clear();
        self.entries.clear();
        self.first = 0;
        self.description_first = 0;
        let mut seen = std::collections::BTreeSet::new();
        let writable_directory = self.profile_root.join("saves");
        let legacy_directory = self.app_root.join("saves");
        let (legacy_paths, legacy_failed) = match self
            .campaign_filename
            .as_deref()
            .map(|filename| crate::save_menu::matching_legacy_paths(&self.app_root, filename))
        {
            Some(Ok(paths)) => (
                paths.into_iter().collect::<std::collections::BTreeSet<_>>(),
                false,
            ),
            Some(Err(error)) => {
                eprintln!("Load Game: {error}");
                self.notices
                    .push(openmt2001::user_files::saves_cannot_be_listed(
                        &legacy_directory,
                        &error,
                    ));
                (std::collections::BTreeSet::new(), true)
            }
            None => (std::collections::BTreeSet::new(), false),
        };
        let writable_ids = match crate::save_menu::list_slots(&self.profile_root) {
            Ok(slots) => slots.into_iter().map(|slot| slot.id).collect(),
            Err(error) => {
                self.notices
                    .push(openmt2001::user_files::saves_cannot_be_listed(
                        &writable_directory,
                        &error,
                    ));
                std::collections::BTreeSet::new()
            }
        };
        for directory in &self.directories {
            if legacy_failed && directory == &legacy_directory && directory != &writable_directory {
                continue;
            }
            if !self.directory_visible(directory) {
                continue;
            }
            let files = match fs::read_dir(directory) {
                Ok(f) => f,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => {
                    eprintln!("Load Game: {}: {e}", directory.display());
                    self.notices
                        .push(openmt2001::user_files::saves_cannot_be_listed(
                            directory,
                            &e.to_string(),
                        ));
                    continue;
                }
            };
            for file in files {
                // One entry the system will not describe never hides the
                // others.
                let Ok(file) = file else { continue };
                let Ok(kind) = file.file_type() else { continue };
                let regular = kind.is_file();
                let path = file.path();
                if directory == &legacy_directory
                    && directory != &writable_directory
                    && !legacy_paths.contains(&path)
                {
                    continue;
                }
                if !path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("sav"))
                    || !regular
                {
                    continue;
                }
                let canonical = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                if !seen.insert(canonical) {
                    continue;
                }
                // 494ac0 lists each file's stem, like the Save list (497660).
                let name = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let modified = file
                    .metadata()
                    .ok()
                    .and_then(|metadata| metadata.modified().ok());
                let writable_id = (directory == &writable_directory)
                    .then(|| file.file_name().to_str().map(str::to_owned))
                    .flatten()
                    .filter(|id| writable_ids.contains(id));
                self.entries
                    .push(Entry::read(path, name, modified, writable_id));
            }
        }
        self.entries.sort_by(|a, b| {
            crate::save_menu::compare_save_entries(
                &a.path.file_name().unwrap_or_default().to_string_lossy(),
                &b.path.file_name().unwrap_or_default().to_string_lossy(),
            )
            // Different import/profile directories may contain the same
            // name; retain a deterministic target for each displayed row.
            .then_with(|| a.path.cmp(&b.path))
        });
        // Original 494ac0 clears the list selection at +0x388 after the
        // enumeration, including when a saved game already occupies row 0.
        self.chosen = None;
    }
    pub fn count(&self) -> usize {
        if self.refusal_prompt.is_some() {
            1
        } else if self.delete_confirmation.is_some() {
            2
        } else {
            3 + self.entries.len() + 6
        }
    }
    /// The bottom generic buttons share this +0x333 disabled state.
    pub fn generic_button_enabled(&self, i: usize) -> bool {
        match i {
            0 => self.chosen.is_some() && !self.busy,
            1 => true,
            2 => self
                .chosen
                .and_then(|row| self.entries.get(row))
                .is_some_and(|entry| entry.writable_id.is_some()),
            _ => false,
        }
    }
    pub fn prompt_pending(&self) -> bool {
        self.refusal_prompt.is_some() || self.delete_confirmation.is_some()
    }
    /// 0x42a1f0 samples physical reply edges only after the opening UI tick.
    pub fn ui_event1(&mut self, sample: crate::desktop_quit::Sample) -> bool {
        let edges = self.prompt_keys.event1(sample);
        let mut replied = false;
        for (button, edge) in edges.into_iter().enumerate() {
            if edge && self.prompt_pending() {
                self.activate(button);
                replied = true;
            }
        }
        replied
    }
    pub fn prompt_request(&self) -> Option<crate::prompt::Request> {
        self.refusal_prompt.clone().or_else(|| {
            let dialog = self.generic_prompt()?;
            Some(crate::prompt::Request {
                script: None,
                dialog: Some(dialog),
                title: dialog.title,
                body: dialog.body,
                dismissal_id: 0,
                card: None,
            })
        })
    }
    pub fn refuse(&mut self, failure: Failure) {
        self.busy = false;
        let requested = self.request.take();
        // The name the list shows for the save the player picked.
        let save = requested
            .as_deref()
            .and_then(|path| path.file_stem())
            .map(|stem| stem.to_string_lossy().into_owned())
            .or_else(|| {
                self.chosen
                    .and_then(|row| self.entries.get(row))
                    .map(|entry| entry.name.clone())
            })
            .unwrap_or_default();
        self.refusal_prompt = self.refusal_messages.prompt(&failure, &save);
        if self.refusal_prompt.is_some() {
            self.prompt_keys.open(self.pointer_position);
        }
        self.message = None;
        // The full detail always goes to the log; the player gets the notice.
        // A refusal whose notice this version of the game does not carry still
        // has the log line.
        if self.refusal_prompt.is_none()
            || matches!(
                failure,
                Failure::Storage(_) | Failure::Damaged(_) | Failure::Unreadable(_)
            )
        {
            self.fail(failure.to_string());
        }
    }
    fn fail(&mut self, error: String) {
        eprintln!("Load Game: {error}");
        self.message = Some(error);
    }
    /// The Delete Saved Game confirmation while it is the visible prompt (a
    /// refusal notice is drawn over it first).
    pub fn delete_prompt(&self) -> Option<crate::human_dialog::Dialog> {
        if self.refusal_prompt.is_some() {
            return None;
        }
        self.generic_prompt()
    }
    /// Original 495191 opens the shared 0x88c0d4 generic prompt. Its
    /// answer callback remains local to Load and deletes only a profile slot.
    pub fn generic_prompt(&self) -> Option<crate::human_dialog::Dialog> {
        let id = self.delete_confirmation.as_ref()?;
        let display = id.rsplit_once('.').map_or(id.as_str(), |(name, _)| name);
        // 4950f0 passes the stem's code-page bytes, drawn through row 0.
        let name = ui::text_field::code_page(display);
        Some(crate::human_dialog::Dialog {
            // 495191 never sets a portrait on the 88c0d4 owner.
            portrait: crate::human_dialog::NO_PORTRAIT,
            title: 0x65e,
            body: 0x660,
            arguments: [
                crate::human_dialog::Argument::name(&name),
                crate::human_dialog::Argument::Integer(0),
                crate::human_dialog::Argument::Integer(0),
            ],
            argument_count: 1,
            buttons: [0x664, 0x665],
            button_count: 2,
            timeout: false,
            ..crate::human_dialog::Dialog::default()
        })
    }
    pub fn reveal(&mut self, i: usize) {
        if !self.prompt_pending() && i >= 3 && i < 3 + self.entries.len() {
            let row = i - 3;
            if row < self.first {
                self.first = row;
            } else if row >= self.first + self.list_layout.visible_rows() {
                self.first = row + 1 - self.list_layout.visible_rows();
            }
        }
    }
    fn info_rows(&self) -> usize {
        self.chosen
            .and_then(|index| self.entries.get(index))
            .and_then(|entry| entry.metadata.as_ref().ok())
            .and_then(|words| self.level_text.description(words[0], &self.strings))
            .and_then(|text| {
                openmt2001::prompt_queue::wrap_with_gap(
                    &self.description_tab,
                    &text,
                    (self.bounds[21][2] - self.bounds[21][0] - 18.).trunc() as i32,
                    -1,
                )
                .ok()
            })
            .map_or(0, |(offsets, _)| offsets.len().saturating_sub(1))
    }
    /// 0x4326d0/0x432600 retain the final viewport with an empty bottom row.
    fn scroll_maximum(&self, index: usize) -> usize {
        let (rows, visible) = if index == 0 {
            (self.entries.len(), self.list_layout.visible_rows())
        } else {
            (self.info_rows(), self.info_layout.visible_rows())
        };
        ui::list_slider_extent(rows, visible) as usize
    }
    pub fn back(&mut self) {
        self.activate(1);
    }
    pub fn scroll(&mut self, delta: i32) {
        if self.prompt_pending() {
            return;
        }
        if self.over_description {
            self.description_first = (self.description_first as i32 + delta)
                .clamp(0, self.scroll_maximum(1) as i32)
                as usize;
            return;
        }
        self.first = (self.first as i32 + delta).clamp(0, self.scroll_maximum(0) as i32) as usize;
    }
    pub fn is_scroll_track(&self, origin: Option<usize>) -> bool {
        origin.is_some_and(|i| i == 3 + self.entries.len() + 2 || i == 3 + self.entries.len() + 5)
    }
    // 4945c6 constructs the vertical scrollbars; 431f50 gives their arrows mode 4.
    pub fn scroll_arrow(&self, i: usize) -> bool {
        if !self.visible || self.busy || self.prompt_pending() {
            return false;
        }
        let Some(control) = i.checked_sub(3 + self.entries.len()) else {
            return false;
        };
        if control >= 6 {
            return false;
        }
        let (index, part) = (control / 3, control % 3);
        part < 2 && self.scroll_maximum(index) > 0
    }
    pub(crate) fn scroll_arrow_bar(&self, i: usize) -> Option<usize> {
        self.scroll_arrow(i)
            .then(|| (i - 3 - self.entries.len()) / 3)
    }
    /// 0x43c8e0 sends held event 5 to 0x432360; 0x432260 samples and
    /// clamps the pointer before 0x432600 synchronizes the attached list.
    /// Retain the pressed track even when the pointer leaves its bounds.
    pub fn drag_track(&mut self, origin: Option<usize>, p: [f32; 2]) -> bool {
        if !self.visible || self.busy || self.prompt_pending() || !self.is_scroll_track(origin) {
            return false;
        }
        let index = usize::from(origin == Some(3 + self.entries.len() + 5));
        let maximum = self.scroll_maximum(index);
        let next = ui::slider_selection(
            ui::slider_track([LIST_SCROLL, INFO_SCROLL][index], true),
            p[1],
            maximum as i32,
            true,
        ) as usize;
        let first = if index == 0 {
            &mut self.first
        } else {
            &mut self.description_first
        };
        let changed = *first != next;
        *first = next;
        changed
    }
    /// 0x431c90 event 5 selects the current valid row and sends 0x1c to
    /// 0x4950f0. Event 4/6 (press/release) does not change that selection.
    pub fn held_pointer(&mut self, origin: Option<usize>, p: [f32; 2]) -> bool {
        if !self.visible || self.busy || self.prompt_pending() {
            return false;
        }
        if self.is_scroll_track(origin) {
            return self.drag_track(origin, p);
        }
        if origin.is_some_and(|i| self.scroll_arrow(i)) {
            return false;
        }
        let Some(row) = self.hit(p).and_then(|i| i.checked_sub(3)) else {
            return false;
        };
        if row >= self.entries.len() {
            return false;
        }
        let changed =
            self.chosen != Some(row) || self.description_first != 0 || self.message.is_some();
        self.chosen = Some(row);
        self.description_first = 0;
        self.message = None;
        changed
    }
    pub fn is_list_row(&self, hit: Option<usize>) -> bool {
        hit.is_some_and(|i| i >= 3 && i < 3 + self.entries.len())
    }
    pub fn pointer(&mut self, p: [f32; 2]) {
        self.pointer_position = Some(p);
        if self.prompt_pending() {
            return;
        }
        let [l, t, r, b] = self.bounds[21];
        self.over_description = p[0] >= l && p[0] <= r && p[1] >= t && p[1] <= b;
    }
    pub fn hit(&self, p: [f32; 2]) -> Option<usize> {
        let inside = |b: [f32; 4]| p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3];
        if self.prompt_pending() {
            return None;
        }
        for (i, part) in [23, 24, 22].iter().enumerate() {
            // Native 443398 returns before generic hit/callback handling when
            // this child carries the +0x333 disabled state.
            if inside(self.bounds[*part]) && self.generic_button_enabled(i) {
                return Some(i);
            }
        }
        for (index, bounds) in [LIST_SCROLL, INFO_SCROLL].into_iter().enumerate() {
            let arrows = ui::slider_arrows(bounds, true);
            let part = if inside(arrows[0]) {
                Some(0)
            } else if inside(arrows[1]) {
                Some(1)
            } else if inside(ui::slider_track(bounds, true)) {
                Some(2)
            } else {
                None
            };
            if let Some(part) = part {
                return Some(3 + self.entries.len() + index * 3 + part);
            }
        }
        if let Some(row) = self.list_layout.hit(p, self.first, self.entries.len()) {
            return Some(3 + row);
        }
        None
    }
    pub fn activate(&mut self, i: usize) {
        if self.refusal_prompt.is_some() {
            if i <= 1 {
                self.refusal_prompt = None;
                self.prompt_keys = Default::default();
            }
            return;
        }
        if let Some(id) = self.delete_confirmation.take() {
            self.prompt_keys = Default::default();
            if i == 0 {
                match crate::save_menu::delete_slot(&self.profile_root, &id) {
                    Ok(()) => self.open(),
                    Err(error) => self.fail(error),
                }
            }
            return;
        }
        // Keyboard activation uses the same disabled child state as pointer
        // input; it must not bypass the native generic-button guard.
        if i < 3 && !self.generic_button_enabled(i) {
            return;
        }
        if self.busy && i != 1 {
            return;
        }
        if i >= 3 + self.entries.len() {
            let control = i - 3 - self.entries.len();
            if control < 6 {
                let (index, part) = (control / 3, control % 3);
                let bounds = [LIST_SCROLL, INFO_SCROLL][index];
                let maximum = self.scroll_maximum(index);
                let current = if index == 0 {
                    self.first
                } else {
                    self.description_first
                };
                let selected = match part {
                    0 => current.saturating_sub(1),
                    1 => current.saturating_add(1).min(maximum),
                    _ => self.pointer_position.map_or(current, |point| {
                        ui::slider_selection(
                            ui::slider_track(bounds, true),
                            point[1],
                            maximum as i32,
                            true,
                        ) as usize
                    }),
                };
                if index == 0 {
                    self.first = selected;
                } else {
                    self.description_first = selected;
                }
            }
            return;
        }
        match i {
            0 => {
                if let Some(e) = self.chosen.and_then(|i| self.entries.get(i)) {
                    match &e.metadata {
                        Ok(_) => {
                            self.request = Some(e.path.clone());
                            self.busy = true;
                        }
                        Err(reason) => {
                            // The list could not read this save's header: say
                            // so on screen (it used to reach the log only).
                            let failure = if reason.contains("(os error ") {
                                Failure::Unreadable(reason.clone())
                            } else {
                                Failure::Damaged(reason.clone())
                            };
                            self.request = Some(e.path.clone());
                            self.refuse(failure);
                        }
                    }
                }
            }
            1 => self.visible = false,
            2 => {
                if let Some(entry) = self.chosen.and_then(|index| self.entries.get(index))
                    && let Some(id) = &entry.writable_id
                {
                    self.delete_confirmation = Some(id.clone());
                    self.prompt_keys.open(self.pointer_position);
                    self.message = None;
                }
                // Imported original saves stay read-only; like a press
                // on an inactive control, Delete then does nothing.
            }
            i => {
                if i - 3 < self.entries.len() {
                    self.chosen = Some(i - 3);
                    self.description_first = 0;
                    self.message = None;
                }
            }
        }
    }
    pub fn draw(
        &self,
        renderer: &Renderer,
        selected: Option<usize>,
        pressed: bool,
        pressed_origin: Option<usize>,
        panel_alpha: u8,
    ) -> Result<PreparedScene, String> {
        let surfaces = self.surfaces(selected, pressed, pressed_origin, panel_alpha)?;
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
    /// The panel in draw order: mesh, 494d70's rectangles, sliders,
    /// headings, then the fonts.
    fn surfaces(
        &self,
        selected: Option<usize>,
        pressed: bool,
        pressed_origin: Option<usize>,
        panel_alpha: u8,
    ) -> Result<Vec<Surface>, String> {
        let mut shapes = Surface::solid();
        let mut slider_shapes = Surface::solid();
        let mut headings = Surface::solid();
        let mut controls = Vec::new();
        let mut fonts = self.fonts.clone();
        let mut list_fonts = self.list_fonts.clone();
        let mut description_fonts = self.description_fonts.clone();
        let mut title_fonts = self.title_fonts.clone();
        shapes.rect(
            self.bounds[6],
            [0xff0000ff, 0xff0000ff, 0x800000ff, 0x800000ff],
        );
        for part in [8, 11] {
            shapes.rect(self.bounds[part], [0xbb000a28; 4]);
        }
        for (part, id) in [(9, 0x65b), (10, 0x65c)] {
            headings.rect(
                self.bounds[part],
                [0xff909090, 0xff909090, 0x80909090, 0x80909090],
            );
            let mut b = self.bounds[part];
            b[1] += 4.;
            ui::text(
                &mut fonts,
                &self.tab,
                &self.strings[id],
                b,
                true,
                0xffffffff,
            )?;
        }
        let mut title = self.bounds[6];
        title[1] += 3.;
        ui::text(
            &mut title_fonts,
            &self.title_tab,
            &self.strings[0x641],
            title,
            true,
            0xffffffff,
        )?;
        for (i, e) in self
            .entries
            .iter()
            .enumerate()
            .skip(self.first)
            .take(self.list_layout.visible_rows())
        {
            let row = self.list_layout.text_bounds(i - self.first);
            ui::list_highlight(
                &mut shapes,
                self.list_layout,
                i - self.first,
                self.chosen == Some(i),
                selected == Some(3 + i),
                self.ui_tick,
            );
            let (name, timestamp) = row_columns(row);
            ui::text_fit(
                &mut list_fonts,
                &self.list_tab,
                &self.name_glyphs(&self.list_tab, &e.name),
                name,
                false,
                0xffffffff,
            )?;
            if let Some(modified) = crate::save_menu::format_modified_local(e.modified) {
                ui::text_fit(
                    &mut list_fonts,
                    &self.list_tab,
                    &modified,
                    timestamp,
                    false,
                    0xff6ed1e1,
                )?;
            }
        }
        // 494d70 fills each caption bar, then the value band under it; the
        // captions carry text attribute 16.
        for (part, id) in [(12, 1612), (14, 1615), (16, 1613), (18, 1619), (20, 1703)] {
            shapes.rect(self.bounds[part], [ui::FIELD_HEADER_BAR; 4]);
            shapes.rect(self.bounds[part + 1], [ui::FIELD_VALUE_BAND; 4]);
            information_text(
                &mut fonts,
                &self.tab,
                &self.strings[id],
                self.bounds[part],
                ui::FIELD_CAPTION_COLOR,
            )?;
        }
        if let Some(entry) = self.chosen.and_then(|i| self.entries.get(i)) {
            information_text(
                &mut fonts,
                &self.tab,
                &self.name_glyphs(&self.tab, &entry.name),
                self.bounds[13],
                0xffffffff,
            )?;
            if let Ok(words) = entry.metadata {
                let title = self.level_text.title(words[0], &self.strings);
                information_text(&mut fonts, &self.tab, &title, self.bounds[15], 0xffffffff)?;
                information_text(
                    &mut fonts,
                    &self.tab,
                    &ascii(&words[1].to_string()),
                    self.bounds[17],
                    0xffffffff,
                )?;
                let money = f32::from_bits(words[2]);
                let symbol = self
                    .strings
                    .get(2243)
                    .ok_or("Load currency symbol missing")?;
                let suffix = self.strings.get(2244).and_then(|row| row.first()) != Some(&0x4c);
                if let Ok(money_text) = ui::formatted_float_money(money, symbol, suffix) {
                    information_text(
                        &mut fonts,
                        &self.tab,
                        &money_text,
                        self.bounds[19],
                        0xffffffff,
                    )?;
                }
                if let Some(description) = self.level_text.description(words[0], &self.strings) {
                    let info = self.bounds[21];
                    let (offsets, wrapped) = openmt2001::prompt_queue::wrap_with_gap(
                        &self.description_tab,
                        &description,
                        (info[2] - info[0] - 18.).trunc() as i32,
                        -1,
                    )?;
                    for (line, range) in offsets
                        .windows(2)
                        .skip(self.description_first)
                        .take(self.info_layout.visible_rows())
                        .enumerate()
                    {
                        let end = range[1].saturating_sub(1).min(wrapped.len());
                        let row = &wrapped[range[0].min(end)..end];
                        ui::text_widget_style0(
                            &mut description_fonts,
                            &self.description_tab,
                            row,
                            self.info_layout.text_bounds(line),
                            0xffffffff,
                        )?;
                    }
                }
            }
        }
        for (index, bounds, value, maximum) in [
            (0, LIST_SCROLL, self.first, self.scroll_maximum(0)),
            (
                1,
                INFO_SCROLL,
                self.description_first,
                self.scroll_maximum(1),
            ),
        ] {
            // Keep the native 0x432360 held track state even if the pointer
            // leaves it. Arrow children do not press the handle bevel.
            let track = ui::slider_track(bounds, true);
            let held_track =
                pressed && pressed_origin == Some(3 + self.entries.len() + index * 3 + 2);
            let slider = ui::Slider {
                bounds,
                vertical: true,
                value: value as f32,
                range: [0., maximum as f32],
                pointer: self.pointer_position,
                pressed: if held_track {
                    Some([(track[0] + track[2]) / 2., (track[1] + track[3]) / 2.])
                } else {
                    (pressed
                        && selected.is_some_and(|i| {
                            i >= 3 + self.entries.len() + index * 3
                                && i < 3 + self.entries.len() + index * 3 + 2
                        }))
                    .then_some(self.pointer_position)
                    .flatten()
                },
            };
            let (rows, visible) = if index == 1 {
                (self.info_rows(), self.info_layout.visible_rows())
            } else {
                (self.entries.len(), self.list_layout.visible_rows())
            };
            slider.paint_with_extent(
                &mut slider_shapes,
                &mut controls,
                &self.slider_textures,
                ui::list_slider_extent(rows, visible),
            );
        }
        for (i, part) in [23, 24, 22].iter().enumerate() {
            let b = self.bounds[*part];
            let disabled = !self.generic_button_enabled(i);
            ui::button(
                &mut shapes,
                b,
                if i == 0 { [80, 148, 34] } else { [175, 6, 6] },
                selected == Some(i),
                pressed && selected == Some(i),
                disabled,
            )?;
            // Load action builder 493f90 selects style 9.
            ui::text_widget_style9(
                &mut fonts,
                &self.tab,
                &self.strings[[1435, 1439, 1434][i]],
                b,
                if disabled { 0xff777777 } else { 0xffffffff },
            )?;
        }
        let mut surfaces = self.base.clone();
        crate::menu::modal_frame::set_alpha(&mut surfaces, panel_alpha);
        surfaces.push(shapes);
        surfaces.push(slider_shapes);
        surfaces.extend(controls);
        // Original 43e790 submits list/info slider children before the Load
        // parent headings; the y70 list arrow sits under the y71..94 title.
        surfaces.push(headings);
        surfaces.extend(fonts);
        surfaces.extend(list_fonts);
        surfaces.extend(title_fonts);
        surfaces.extend(description_fonts);
        Ok(surfaces)
    }
}
/// Native 494c90/494cb0 append the name and formatted modified time as two
/// list fields. The supplied 430 Load frame places the cyan field to the
/// right of the name; the same original panel family uses these widths in
/// the Save list. Selection highlights the entire row behind both fields.
fn row_columns([left, top, right, bottom]: [f32; 4]) -> ([f32; 4], [f32; 4]) {
    (
        [left + 3., top, left + 151., bottom],
        [left + 155., top, right, bottom],
    )
}

/// 4940f0 configures every information caption and value with style 9;
/// 4406a0 centres using the row's glyph extent measured by 4e79b0.
fn information_text(
    pages: &mut [Surface],
    tab: &[u8],
    encoded: &[u8],
    bounds: [f32; 4],
    color: u32,
) -> Result<(), String> {
    ui::text_widget_style9(pages, tab, encoded, bounds, color)
}

#[cfg(test)]
#[path = "load_list_order_tests.rs"]
mod load_list_order_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_that_cannot_be_read_names_its_file() {
        let path = PathBuf::from("profiles/selected/saves/vanished.sav");
        let entry = Entry::read(path.clone(), "vanished".into(), None, None);
        let error = entry.metadata.unwrap_err();
        assert!(error.starts_with(&path.display().to_string()), "{error}");
    }

    fn register_text(
        catalog: &mut openmt2001::level_catalog::Catalog,
        id: i32,
        labels: openmt2001::level_catalog::Labels,
    ) {
        catalog
            .register(
                openmt2001::level_catalog::Registration {
                    id,
                    directory: b"CUSTOM/Example".to_vec(),
                    labels,
                    checksum: 0,
                },
                false,
                true,
            )
            .unwrap();
    }

    #[test]
    fn load_list_arrows_start_below_the_header() {
        assert_eq!(
            ui::slider_arrows(LIST_SCROLL, true),
            [[303., 95., 319., 111.], [303., 366., 319., 382.]]
        );
        assert_eq!(
            ui::slider_track(LIST_SCROLL, true),
            [303., 113., 319., 364.]
        );
    }

    #[test]
    fn registered_literal_text_retains_first_id_and_empty_description() {
        use openmt2001::level_catalog::{Catalog, Labels};
        let mut catalog = Catalog::default();
        register_text(
            &mut catalog,
            500000,
            Labels::Literal {
                title: b"Custom title".to_vec(),
                description: b"Custom description".to_vec(),
            },
        );
        register_text(
            &mut catalog,
            500000,
            Labels::Literal {
                title: b"Duplicate".to_vec(),
                description: vec![],
            },
        );
        register_text(
            &mut catalog,
            500001,
            Labels::Literal {
                title: vec![0x80],
                description: vec![],
            },
        );
        let text = LevelTextCatalog::new(&catalog, &[]);
        drop(catalog); // Panels own the text, independent of catalog lifetime.
        assert_eq!(text.title(500000, &[]), ascii("Custom title"));
        assert_eq!(
            text.description(500000, &[]),
            Some(ascii("Custom description"))
        );
        assert_eq!(text.title(500001, &[]), vec![31]);
        assert_eq!(text.description(500001, &[]), None);
    }

    #[test]
    fn localized_text_preserves_language_glyphs_and_registered_empty_values() {
        use openmt2001::level_catalog::{Catalog, Labels};
        let mut catalog = Catalog::default();
        register_text(
            &mut catalog,
            500000,
            Labels::Localized {
                title: 0,
                description: 1,
            },
        );
        register_text(
            &mut catalog,
            200001,
            Labels::Localized {
                title: 2,
                description: 2,
            },
        );
        let strings = vec![vec![128, 201, 0], vec![199, 42], vec![]];
        let text = LevelTextCatalog::new(&catalog, &strings);
        assert_eq!(text.title(500000, &strings), strings[0]);
        assert_eq!(text.description(500000, &strings), Some(strings[1].clone()));
        assert!(text.title(200001, &strings).is_empty());
        assert_eq!(text.description(200001, &strings), None);
    }

    #[test]
    fn missing_registration_or_language_rows_use_safe_builtin_fallbacks() {
        use openmt2001::level_catalog::{Catalog, Labels};
        let mut strings = vec![vec![]; 1958];
        strings[1956] = vec![81];
        strings[1957] = vec![82];
        let mut catalog = Catalog::default();
        register_text(
            &mut catalog,
            200001,
            Labels::Localized {
                title: u32::MAX,
                description: u32::MAX,
            },
        );
        for text in [
            LevelTextCatalog::default(),
            LevelTextCatalog::new(&catalog, &strings),
        ] {
            assert_eq!(text.title(200001, &strings), vec![81]);
            assert_eq!(text.description(200001, &strings), Some(vec![82]));
            for id in [0, 500099, u32::MAX] {
                assert_eq!(text.title(id, &[]), ascii(&format!("Level {id}")));
                assert_eq!(text.description(id, &[]), None);
            }
            assert_eq!(text.description(200001, &[]), None);
        }
    }

    #[test]
    #[ignore = "requires original v1.4 executable and supplied original save"]
    fn original_load_delete_confirmation_and_profile_scope() {
        // 4950f0 event12 index2 opens the generic delete question; index0
        // accepts through 494f30, while a nonzero answer returns untouched.
        let directory = fs::read(openmt2001::fixtures::path("ARCHIVE_DIR")).unwrap();
        let archive = fs::read(openmt2001::fixtures::path("ARCHIVE_BIN")).unwrap();
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let (_, bounds) = ui::panel_base(
            &index,
            &archive,
            "gamedata2\\brand_new_panels\\load_menu_V2.tm",
            &[0, 1, 2, 3, 4, 5, 7],
        )
        .unwrap();
        let native_slider = |parent: [f32; 4]| {
            let x = (parent[2] - 16.).trunc();
            let y = parent[1].trunc();
            let height = (parent[3] - parent[1]).trunc();
            [x, y, x + 16., y + height]
        };
        assert_eq!(native_slider(bounds[8]), LIST_SCROLL);
        assert_eq!(native_slider(bounds[21]), INFO_SCROLL);
        // v1.4 4321e0→432a80, recorded by native_load_info_slider.py for
        // the original Load information track with paint extent one. Its
        // input offset may still be clamped to zero by the list itself.
        let info_track = ui::slider_track(INFO_SCROLL, true);
        assert_eq!(
            ui::slider_handle(info_track, 0, 1, true),
            [593., 305., 599., 332.5]
        );
        assert_eq!(
            ui::slider_handle(info_track, 1, 1, true),
            [593., 332.5, 599., 360.]
        );
        assert_eq!(ui::slider_background(info_track, true, true).1, 0xcc183088);
        let original = openmt2001::fixtures::path("SAVE_ONE");
        let original_bytes = fs::read(&original).unwrap();
        let scratch_root = openmt2001::fixtures::ScratchDirectory::new("LOAD_DELETE");
        let root = scratch_root.0.clone();
        fs::create_dir_all(&root).unwrap();
        let slot = crate::save_menu::write_target(
            &root,
            &crate::save_menu::Target::NewName("V2 Delete Gate".into()),
            &original_bytes,
        )
        .unwrap();
        let mut load = Load {
            base: Vec::new(),
            info_layout: openmt2001::frontend_list::Layout::new([338., 287., 588., 379.], 12., 3.)
                .unwrap(),
            bounds: vec![[0.; 4]; 25],
            fonts: Vec::new(),
            tab: Vec::new(),
            list_fonts: Vec::new(),
            list_tab: Vec::new(),
            list_layout: openmt2001::frontend_list::Layout::new([20., 40., 284., 302.], 11., 3.)
                .unwrap(),
            description_fonts: Vec::new(),
            description_tab: Vec::new(),
            slider_textures: Vec::new(),
            title_fonts: Vec::new(),
            title_tab: Vec::new(),
            level_text: LevelTextCatalog::default(),
            strings: Vec::new(),
            directories: vec![root.join("saves"), original.parent().unwrap().to_path_buf()],
            app_root: root.clone(),
            import_directory: original.parent().unwrap().to_path_buf(),
            campaign_filename: None,
            profile_root: root.clone(),
            entries: Vec::new(),
            chosen: None,
            first: 0,
            description_first: 0,
            over_description: false,
            pointer_position: None,
            ui_tick: 0,
            visible: false,
            busy: false,
            request: None,
            notices: Vec::new(),
            message: None,
            delete_confirmation: None,
            refusal_messages: refusal::Messages::default(),
            refusal_prompt: None,
            prompt_keys: Default::default(),
        };
        load.open();
        assert_eq!(
            load.chosen, None,
            "native 494cec clears the initial selection"
        );
        for part in [22, 23, 24] {
            load.bounds[part] = bounds[part];
        }
        let center =
            |[left, top, right, bottom]: [f32; 4]| [(left + right) * 0.5, (top + bottom) * 0.5];
        assert_eq!(
            load.hit(center(bounds[23])),
            None,
            "disabled Load button must not admit a pointer event"
        );
        load.activate(0); // keyboard selection also cannot invoke disabled Load
        assert!(load.request.is_none() && !load.busy);
        let listed = load.entries.len();
        assert!(listed >= 2);
        let original_row = load
            .entries
            .iter()
            .position(|entry| entry.path == original)
            .unwrap();
        assert_eq!(
            load.entries[original_row].modified,
            fs::metadata(&original).unwrap().modified().ok()
        );
        load.chosen = Some(original_row);
        assert_eq!(
            load.hit(center(bounds[22])),
            None,
            "original-import Delete is a disabled generic button"
        );
        load.activate(2);
        assert!(load.delete_confirmation.is_none());
        assert!(
            load.message.is_none(),
            "keyboard activation cannot bypass disabled Delete"
        );
        let writable_row = load
            .entries
            .iter()
            .position(|entry| entry.writable_id.as_deref() == Some("V2 Delete Gate.sav"))
            .unwrap();
        assert_eq!(
            load.entries[writable_row].modified,
            fs::metadata(&slot).unwrap().modified().ok()
        );
        for row in [original_row, writable_row] {
            assert!(
                crate::save_menu::format_modified_local(load.entries[row].modified)
                    .is_some_and(|text| text.contains(&(b':' - 32)) && text.contains(&0))
            );
        }
        let (name, time) = row_columns([20., 40., 300., 54.]);
        assert_eq!(name, [23., 40., 171., 54.]);
        assert_eq!(time, [175., 40., 300., 54.]);
        assert!(name[2] < time[0] && time[2] == 300.);
        let (next_name, next_time) = row_columns([20., 54., 300., 68.]);
        assert_eq!(next_name, [23., 54., 171., 68.]);
        assert_eq!(next_time, [175., 54., 300., 68.]);
        for i in 0..30 {
            load.entries.push(Entry {
                path: root.join(format!("synthetic{i}.sav")),
                name: format!("synthetic{i}"),
                metadata: Err("input-only row".into()),
                modified: None,
                writable_id: None,
            });
        }
        load.bounds[8] = bounds[8];
        let list = bounds[8];
        let mut viewport = list;
        viewport[3] -= 25.;
        viewport[2] -= 16.;
        load.list_layout = openmt2001::frontend_list::Layout::new(viewport, 11., 3.).unwrap();
        let unpainted_strip = [(list[0] + list[2]) * 0.5, viewport[3] + 1.];
        assert!(unpainted_strip[1] < list[3]);
        assert_eq!(
            load.hit(unpainted_strip),
            None,
            "native list viewport rejects the lower strip"
        );
        load.pointer(unpainted_strip);
        if let Some(index) = load.hit(unpainted_strip) {
            load.reveal(index);
        }
        assert_eq!(
            load.first, 0,
            "hover below the painted rows must not auto-scroll"
        );
        let down = center(ui::slider_arrows(LIST_SCROLL, true)[1]);
        load.pointer(down);
        load.activate(load.hit(down).unwrap());
        assert_eq!(load.first, 1, "list bottom arrow advances one row");
        let up = center(ui::slider_arrows(LIST_SCROLL, true)[0]);
        load.pointer(up);
        load.activate(load.hit(up).unwrap());
        assert_eq!(load.first, 0, "list top arrow reverses one row");
        load.entries.truncate(listed);
        load.chosen = Some(writable_row);
        load.activate(2);
        assert_eq!(load.count(), 2);
        let dialog = load.generic_prompt().unwrap();
        assert_eq!(
            (
                dialog.title,
                dialog.body,
                dialog.buttons,
                dialog.button_count
            ),
            (0x65e, 0x660, [0x664, 0x665], 2)
        );
        assert!(matches!(dialog.arguments[0],
            crate::human_dialog::Argument::Name(name)
                if name.starts_with(b"V2 Delete Gate")));
        assert_eq!(
            load.hit([260., 250.]),
            None,
            "only the shared generic prompt owns modal button hit testing"
        );
        load.activate(1); // No
        assert!(slot.exists());
        load.activate(2);
        load.activate(0); // Yes; validated V2 slot is deleted and list refreshed.
        assert!(!slot.exists());
        assert!(load.visible && load.delete_confirmation.is_none());
        assert_eq!(load.chosen, None, "native list refresh clears selection");
        assert_eq!(load.entries.len(), listed - 1);
        assert_eq!(fs::read(&original).unwrap(), original_bytes);
        fs::remove_dir_all(root).unwrap();
    }

    /// Caption bars and value bands of Name, Scenario, Time, Cash and Scenario
    /// Information in the original load_menu_V2.tm (640x480 panel units).
    const ORIGINAL_LOAD_FIELDS: [([f32; 4], [f32; 4]); 5] = [
        (
            [337.91446, 98.10548, 604.47546, 116.04093],
            [337.91446, 119.04093, 604.47546, 136.97638],
        ),
        (
            [337.91446, 140.07507, 604.4219, 158.1092],
            [337.91446, 161.15662, 604.48016, 179.19075],
        ),
        (
            [337.91446, 182.25648, 604.4485, 200.23598],
            [337.91446, 203.2561, 604.46356, 221.2356],
        ),
        (
            [337.91446, 224.22992, 604.4485, 242.20941],
            [337.91446, 245.22954, 604.46356, 263.20905],
        ),
        (
            [337.91446, 266.19623, 604.4575, 284.09625],
            [337.91446, 287.08127, 604.495, 378.99414],
        ),
    ];
    #[test]
    fn information_text_centres_year_and_captions_by_glyph_extent() {
        // Synthetic digits have the year row's 11-pixel height and 3-pixel
        // y-offset. A taller W ensures this uses row extent, not line height.
        let mut tab = vec![0; 4 + 96 * 44];
        tab[..4].copy_from_slice(&96u32.to_le_bytes());
        for glyph in 0..96 {
            let at = 4 + glyph * 44;
            tab[at + 32..at + 36].copy_from_slice(&8i32.to_le_bytes());
            tab[at + 36..at + 40].copy_from_slice(&11i32.to_le_bytes());
            tab[at + 40..at + 44].copy_from_slice(&3i32.to_le_bytes());
        }
        let w_height = 4 + usize::from(b'W' - 32) * 44 + 36;
        tab[w_height..w_height + 4].copy_from_slice(&20i32.to_le_bytes());
        let mut pages = vec![Surface::solid(); 2];
        let year_bounds = ORIGINAL_LOAD_FIELDS[2].1;
        information_text(&mut pages, &tab, &ascii("1930"), year_bounds, 0xffffffff).unwrap();
        // trunc(203.2561) + trunc((17.9795 - 14) / 2) = 204;
        // then the glyph's +3 offset and the D3D8 -0.5 pixel correction.
        assert_eq!(pages[0].vertices.len(), 24);
        for glyph in pages[0].vertices.as_chunks::<6>().0 {
            let top = glyph.iter().map(|v| v[1]).fold(f32::INFINITY, f32::min);
            assert_eq!(top, 206.5);
        }
        for (caption, value) in ORIGINAL_LOAD_FIELDS {
            for (bounds, color) in [(caption, ui::FIELD_CAPTION_COLOR), (value, 0xffffffff)] {
                let mut pages = vec![Surface::solid(); 2];
                information_text(&mut pages, &tab, &ascii("1930"), bounds, color).unwrap();
                let expected =
                    bounds[1].trunc() + ((bounds[3] - bounds[1] - 14.) * 0.5).trunc() + 2.5;
                let top = pages[0]
                    .vertices
                    .iter()
                    .map(|v| v[1])
                    .fold(f32::INFINITY, f32::min);
                assert_eq!(top, expected);
            }
        }
    }

    #[test]
    #[cfg(feature = "capture")]
    #[ignore = "requires original v1.4 inputs and an offscreen graphics device"]
    fn capture_original_load_scrollbars_and_delete_prompt() {
        use openmt2001::{
            flyby::CameraSample,
            render_scene::{self, OriginalAssets, Request, Source},
        };
        let read = |name| fs::read(openmt2001::fixtures::path(name)).unwrap();
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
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
        let prompt_assets = crate::prompt::Assets::load(
            &index,
            &archive,
            &installer,
            &rows,
            &openmt2001::pe::PeImage::parse(&fs::read(&executable).unwrap()).unwrap(),
        )
        .unwrap();
        let scratch_root = openmt2001::fixtures::ScratchDirectory::new("LOAD_CAPTURE");
        let root = scratch_root.0.clone();
        fs::create_dir_all(&root).unwrap();
        let original = openmt2001::fixtures::path("SAVE_ONE");
        let mut load = Load::new(
            &index,
            &archive,
            &installer,
            &refs,
            original.parent().unwrap().to_path_buf(),
            root.clone(),
            &openmt2001::pe::PeImage::parse(&fs::read(&executable).unwrap()).unwrap(),
        )
        .unwrap();
        let selected = crate::save_menu::selected_profile_root(&root, b"Load capture");
        crate::save_menu::write_new(&selected, &fs::read(&original).unwrap()).unwrap();
        load.select_profile(Some(b"Load capture"));
        load.open();
        assert!(load.entries.len() >= 2);
        for (i, entry) in load.entries.iter_mut().enumerate() {
            entry.modified = Some(
                std::time::UNIX_EPOCH
                    + std::time::Duration::from_secs(1_782_073_260 + i as u64 * 120),
            );
        }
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
        let panel = load.draw(&renderer, None, false, None, 255).unwrap();
        crate::capture_test::capture_scene_overlays(
            &renderer,
            &scene,
            &[&panel],
            "frontend/load-open-unselected-city.png",
        );
        load.chosen = load.entries.iter().position(|entry| entry.path == original);
        // 494d70: green caption bars with the navy value band under each,
        // and mint captions (#391).
        let surfaces = load.surfaces(None, false, None, 255).unwrap();
        let rects = crate::save_dialog::solid_rects(&surfaces[load.base.len()]);
        let mut fields = Vec::new();
        for part in [12, 14, 16, 18, 20] {
            let bar = rects
                .iter()
                .position(|r| *r == (load.bounds[part], ui::FIELD_HEADER_BAR))
                .unwrap();
            assert_eq!(
                rects[bar + 1],
                (load.bounds[part + 1], ui::FIELD_VALUE_BAND)
            );
            fields.push((load.bounds[part], load.bounds[part + 1]));
            let text = &surfaces[load.base.len() + 1..];
            assert!(
                crate::save_dialog::glyphs_in(text, load.bounds[part], ui::FIELD_CAPTION_COLOR) > 0
            );
            assert_eq!(
                crate::save_dialog::glyphs_in(text, load.bounds[part], 0xff00ff00),
                0
            );
        }
        assert_eq!(fields, ORIGINAL_LOAD_FIELDS);
        let panel = load.draw(&renderer, None, false, None, 255).unwrap();
        crate::capture_test::capture_scene_overlays(
            &renderer,
            &scene,
            &[&panel],
            "frontend/load-import-selected-city.png",
        );
        crate::save_menu::write_target(
            &selected,
            &crate::save_menu::Target::NewName("V2 Delete Capture".into()),
            &read("OPENMT2001_SAVE_ONE"),
        )
        .unwrap();
        load.open();
        load.chosen = load
            .entries
            .iter()
            .position(|entry| entry.writable_id.as_deref() == Some("V2 Delete Capture.sav"));
        assert!(load.chosen.is_some());
        load.activate(2);
        assert!(load.delete_confirmation.is_some());
        let panel = load.draw(&renderer, None, false, None, 125).unwrap();
        let dialog = load.delete_prompt().unwrap();
        assert_eq!(dialog.portrait, crate::human_dialog::NO_PORTRAIT);
        let prompt = prompt_assets
            .prepare_screen_confirmation(&renderer, dialog, [-1.; 2], None)
            .unwrap();
        // 495191 raises the same shifted 88c0d4 owner as Save Game.
        crate::save_dialog::assert_original_confirmation_buttons(
            &prompt_assets.frontend_dialog_buttons(2),
        );
        crate::capture_test::capture_scene_overlays(
            &renderer,
            &scene,
            &[&panel, &prompt],
            "frontend/load-v2-delete-prompt-city.png",
        );
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
#[path = "load_metadata_tests.rs"]
mod load_metadata_tests;

// Inert resources for CPU input routing; never rendered or played.
#[cfg(test)]
impl Load {
    pub fn routing_test_fixture() -> Self {
        Self {
            base: Default::default(),
            bounds: vec![[0.; 4]; 25],
            fonts: Default::default(),
            tab: Default::default(),
            list_fonts: Default::default(),
            list_layout: openmt2001::frontend_list::Layout::new([0., 0., 10., 10.], 1., 0.)
                .unwrap(),
            info_layout: openmt2001::frontend_list::Layout::new([0., 0., 10., 10.], 1., 0.)
                .unwrap(),
            list_tab: Default::default(),
            description_fonts: Default::default(),
            description_tab: Default::default(),
            slider_textures: Default::default(),
            title_fonts: Default::default(),
            title_tab: Default::default(),
            strings: Default::default(),
            level_text: Default::default(),
            directories: Default::default(),
            app_root: Default::default(),
            import_directory: Default::default(),
            campaign_filename: Default::default(),
            profile_root: Default::default(),
            entries: Default::default(),
            chosen: Default::default(),
            first: Default::default(),
            description_first: Default::default(),
            over_description: Default::default(),
            pointer_position: Default::default(),
            ui_tick: Default::default(),
            visible: Default::default(),
            busy: Default::default(),
            request: Default::default(),
            notices: Vec::new(),
            message: Default::default(),
            delete_confirmation: Default::default(),
            refusal_messages: Default::default(),
            refusal_prompt: Default::default(),
            prompt_keys: Default::default(),
        }
    }
}

#[cfg(test)]
mod runtime_hardening_tests {
    use super::*;

    fn synthetic_save(cash_bits: u32) -> Vec<u8> {
        [0x2000u32, 16, 7, 2001, cash_bits, 1, u32::MAX, 0]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect()
    }

    #[test]
    fn unreadable_legacy_saves_folder_posts_notice_and_still_lists_profile_saves() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("LOAD_BROKEN_LEGACY_SAVES");
        let app_root = scratch.0.clone();
        // Put a regular file where the legacy saves folder belongs so reading it fails.
        fs::write(app_root.join("saves"), b"not a folder").unwrap();
        let selected = crate::save_menu::selected_profile_root(&app_root, b"Ann");
        crate::save_menu::write_target(
            &selected,
            &crate::save_menu::Target::NewName("Keep".into()),
            &synthetic_save(1000.0_f32.to_bits()),
        )
        .unwrap();
        let mut load = Load::routing_test_fixture();
        load.app_root = app_root.clone();
        load.import_directory = app_root.join("imports");
        load.select_profile(Some(b"Ann"));
        load.open();
        assert_eq!(
            load.entries
                .iter()
                .map(|e| e.name.as_str())
                .collect::<Vec<_>>(),
            ["Keep"],
            "a broken legacy saves folder must never hide the profile's own saves"
        );
        assert_eq!(
            load.notices.len(),
            1,
            "broken legacy saves folder should produce one plain notice: {:?}",
            load.notices
        );
    }

    #[test]
    fn selecting_save_with_non_finite_cash_draws_without_failing() {
        let mut load = Load::routing_test_fixture();
        let tab = ui::synthetic_text_font(8, 11);
        load.bounds = vec![[0., 0., 100., 20.]; 25];
        load.fonts = vec![Surface::solid(); 2];
        load.list_fonts = vec![Surface::solid(); 2];
        load.description_fonts = vec![Surface::solid(); 2];
        load.title_fonts = vec![Surface::solid(); 2];
        load.slider_textures = vec![Surface::solid(); 109];
        load.tab = tab.clone();
        load.list_tab = tab.clone();
        load.description_tab = tab.clone();
        load.title_tab = tab;
        load.strings = vec![(0..96).collect::<Vec<_>>(); 2245];
        load.strings[2243] = vec![b'$' - 32];
        for bits in [
            f32::NAN.to_bits(),
            f32::INFINITY.to_bits(),
            f32::NEG_INFINITY.to_bits(),
            u32::MAX,
        ] {
            load.entries = vec![Entry {
                path: PathBuf::from("corrupt.sav"),
                name: "corrupt".into(),
                metadata: Ok([0, 2001, bits, 0]),
                modified: None,
                writable_id: Some("corrupt.sav".into()),
            }];
            load.chosen = Some(0);
            assert!(
                load.surfaces(None, false, None, 255).is_ok(),
                "non-finite cash bits {bits:#010x} must not fail Load drawing"
            );
        }
    }

    #[test]
    fn load_menu_lists_rotated_autosaves_chronologically_with_local_timestamps_and_corrupt_slot_tolerance()
     {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("LOAD_AUTOSAVE_RING");
        let app_root = scratch.0.clone();
        let selected = crate::save_menu::selected_profile_root(&app_root, b"Ann");
        for n in 1u32..=6 {
            crate::save_menu::PreparedAutosave::prepare(&selected)
                .unwrap()
                .publish(synthetic_save((n as f32 * 100.0).to_bits()))
                .unwrap();
        }
        crate::save_menu::write_quicksave(&selected, &synthetic_save(999.0_f32.to_bits())).unwrap();
        // Corrupt intermediate slot 3 and delete slot 4 to verify resilience.
        let saves = selected.join("saves");
        fs::write(saves.join("autosave-3.sav"), [0xde, 0xad, 0xbe, 0xef]).unwrap();
        fs::remove_file(saves.join("autosave-4.sav")).unwrap();

        let mut load = Load::routing_test_fixture();
        load.app_root = app_root.clone();
        load.import_directory = app_root.join("imports");
        load.select_profile(Some(b"Ann"));
        load.open();

        assert_eq!(
            load.entries
                .iter()
                .map(|e| e.name.as_str())
                .collect::<Vec<_>>(),
            [
                "autosave",
                "autosave-2",
                "autosave-3",
                "autosave-5",
                "quicksave",
            ]
        );
        for entry in &load.entries {
            assert!(
                crate::save_menu::format_modified_local(entry.modified).is_some(),
                "every entry should expose a local timestamp: {}",
                entry.name
            );
        }
        assert!(load.entries[0].metadata.is_ok());
        assert!(load.entries[1].metadata.is_ok());
        assert!(load.entries[2].metadata.is_err());
        assert!(load.entries[3].metadata.is_ok());
        assert!(load.entries[4].metadata.is_ok());
    }
}
