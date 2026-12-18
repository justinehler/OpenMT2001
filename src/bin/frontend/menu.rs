//! Native menu presentation assembled from original panel, glyph and logo bytes.
//! 4954a0 supplies seven regions/colors; 495730 places logos. Text alignment
//! follows the supplied main-menu recording. Destination screens remain explicit.
//! Textures currently use individual images rather than original packed pages;
//! bitmap metrics are native-checked, but line rasterization is a GPU approximation.
//! Unimplemented pending screens remain development UI; desktop Quit uses the shared modal.
use crate::ui::{self, Surface};
use openmt2001::content_path::ContentPath as _;
// The shared modal and the preferred-profile token sit below the menu (#99).
pub(crate) use crate::{desktop_quit, modal_frame, preferred_token};
#[path = "front_main.rs"]
pub(crate) mod front_main;
#[path = "multiplayer_route.rs"]
pub mod multiplayer_route;
#[path = "skirmish_route.rs"]
pub mod skirmish_route;
use openmt2001::{
    archive::ArchiveIndex,
    font::{Font, Layout},
    mesh::CachedMesh,
    render::{PreparedScene, Renderer},
    texture::TextureSet,
    ui_button::{self, Primitive, State},
    ui_mesh,
};
use std::{fs, path::Path};
use winit::keyboard::{Key, NamedKey};
#[cfg(test)]
#[path = "menu_attract_tests.rs"]
mod attract_tests;
#[cfg(test)]
#[path = "menu_profile_original_tests.rs"]
mod profile_original_tests;

#[cfg(test)]
#[path = "menu_held_arrow_tests.rs"]
mod held_arrow_tests;

#[cfg(test)]
#[path = "menu_frontend_repair_tests.rs"]
mod frontend_repair_tests;

pub struct Assets {
    skirmish: Option<skirmish_route::Route>,
    multiplayer: Option<multiplayer_route::Route>,
    settings: crate::settings_menu::Assets,
    planning: crate::build_view::Assets,
    prompts: crate::prompt::Assets,
    portrait_prompts: crate::prompt::Assets,
    event_list: crate::event_list::Assets,
    stats: crate::stats_panel::Assets,
    market_share: crate::market_share_panel::Assets,
    cards: crate::card_panel::Assets,
    business: crate::business_view::Assets,
    auction_notice: crate::auction_notice::Assets,
    auction_panel: crate::auction_panel::Assets,
    notifications: crate::notice_panel::Assets,
    comparison: crate::comparison::Assets,
    locator: crate::locator::Assets,
    adjustment: crate::business_adjustment::Assets,
    profile: Option<crate::profile::Profile>,
    scripts_root: std::path::PathBuf,
    original_profiles: std::path::PathBuf,
    catalog: openmt2001::level_catalog::Catalog,
    profile_root: std::path::PathBuf,
    load: Option<crate::load::Load>,
    single: Option<crate::singleplayer::SinglePlayer>,
    base: Vec<Surface>,
    fonts: Vec<Surface>,
    tab: Vec<u8>,
    labels: Vec<Vec<u8>>,
    mode_labels: Vec<Vec<u8>>,
    language: Vec<Vec<u8>>,
    pub bounds: Vec<[f32; 4]>,
}
impl Assets {
    pub(crate) fn configure_multiplayer(&mut self, options: crate::multiplayer_launch::Options) {
        if let Some(route) = &mut self.multiplayer {
            route.configure_launch(options);
        }
    }
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)] // Independent original-input roots and V2 output roots.
    pub fn load(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        language: &Path,
        scripts: &Path,
        profile_root: std::path::PathBuf,
        save_root: std::path::PathBuf,
        executable: &[u8],
    ) -> Result<Self, String> {
        let image = openmt2001::pe::PeImage::parse(executable)?;
        Self::load_impl(
            index,
            archive,
            installer,
            language,
            scripts,
            profile_root,
            save_root,
            executable,
            &image,
            None,
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn load_shared(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        language: &Path,
        scripts: &Path,
        profile_root: std::path::PathBuf,
        save_root: std::path::PathBuf,
        executable: &[u8],
        image: &openmt2001::pe::PeImage<'_>,
        shared: &crate::ui_text::resources::UiTextResources,
    ) -> Result<Self, String> {
        Self::load_impl(
            index,
            archive,
            installer,
            language,
            scripts,
            profile_root,
            save_root,
            executable,
            image,
            Some(shared),
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn load_impl(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        language: &Path,
        scripts: &Path,
        profile_root: std::path::PathBuf,
        save_root: std::path::PathBuf,
        executable: &[u8],
        image: &openmt2001::pe::PeImage<'_>,
        shared: Option<&crate::ui_text::resources::UiTextResources>,
    ) -> Result<Self, String> {
        let payload = |name: &str| -> Result<&[u8], String> {
            let e = index
                .find(name)
                .ok_or_else(|| format!("missing menu asset {name}"))?;
            archive
                .get(e.offset as usize..(e.offset + e.length) as usize)
                .ok_or("menu asset range".into())
        };
        let mesh = CachedMesh::parse(payload("gamedata2\\brand_new_panels\\main_menu.tm")?)?;
        let regions = ui_mesh::regions(&mesh, 0)?;
        let pos = mesh.positions(0)?;
        let uv = mesh.uvs();
        let mut base = vec![];
        for part in mesh.parts.iter().take(4) {
            let tex = TextureSet::parse(payload(mesh.texture_names[part.texture as usize])?)
                .map_err(|e| e.to_string())?;
            let mut s = Surface::from_cached_texture(&tex.textures[0]);
            for i in part.vertex_indices() {
                s.vertices
                    .push([pos[i][0], -pos[i][1], 0.5, 1., 1., 1., uv[i][0], uv[i][1]]);
                s.alpha.push(255);
            }
            base.push(s);
        }
        let generic = TextureSet::parse(payload("gamedata2\\GenericTextures640\\textures.gtd")?)
            .map_err(|e| e.to_string())?;
        for (part, texture) in [(4, 273), (5, 274), (13, 287)] {
            let mut s = Surface::from_cached_texture(
                generic.textures.get(texture).ok_or("missing menu logo")?,
            );
            let [l, t, r, b] = regions[part].bounds;
            s.quad(
                [[l, t], [l, b], [r, b], [r, t]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [0xffffffff; 4],
            );
            base.push(s);
        }
        let (fonts, tab) = if let Some(shared) = shared {
            (shared.surfaces(4)?, shared.table(4)?.to_vec())
        } else {
            let fonts = TextureSet::parse(payload("gamedata2\\font640\\textures.gtd")?)
                .map_err(|e| e.to_string())?
                .textures[8..10]
                .iter()
                .map(Surface::from_cached_texture)
                .collect();
            let tab = fs::read(installer.content_join("Standard/fonts/coppgoth23p.tab"))
                .map_err(|e| e.to_string())?;
            (fonts, tab)
        };
        let loaded;
        let packed = match shared {
            Some(text) => &text.fonts().language,
            None => {
                loaded = openmt2001::packed_language::PackedLanguage::load(
                    &language.content_join("tycoon"),
                )?;
                &loaded
            }
        };
        let strings = packed.rows();
        let localized = if shared.is_some() {
            strings.iter().map(|s| s.to_vec()).collect()
        } else {
            crate::tooltip::localized_strings(installer, &strings)?
        };
        let strings = localized.iter().map(Vec::as_slice).collect::<Vec<_>>();
        for block in openmt2001::board::Board::from_v14(image)?.blocks {
            strings
                .get(block.text_id as usize)
                .ok_or("original category name leaves language table")?;
        }
        let profile = Some(crate::profile::Profile::load(
            index,
            archive,
            installer,
            &strings,
            profile_root.clone(),
        )?);
        let catalog = crate::campaign_store::load_catalog(image, scripts)?;
        let mut load = crate::load::Load::new(
            index,
            archive,
            installer,
            &strings,
            save_root,
            profile_root.clone(),
            image,
        )?;
        load.set_level_catalog(&catalog);
        let load = Some(load);
        let labels = [0x63d, 0x63e, 0x63f, 0x640, 0x641, 0x68f, 0x643]
            .iter()
            .map(|&i| {
                strings
                    .get(i)
                    .map(|s| s.to_vec())
                    .ok_or("menu language ID".to_string())
            })
            .collect::<Result<Vec<_>, _>>()?;
        let single = Some(crate::singleplayer::SinglePlayer::new_with_image(
            index, archive, installer, scripts, &strings, image,
        )?);
        let mode_labels = [2239, 2226, 2227, 2240, 1439]
            .iter()
            .map(|&i| {
                strings
                    .get(i)
                    .map(|s| s.to_vec())
                    .ok_or("mode label missing".to_owned())
            })
            .collect::<Result<Vec<_>, _>>()?;
        let bounds = (6..13).map(|i| regions[i].bounds).collect();
        let locator =
            crate::locator::Assets::load_with_image(index, archive, installer, &strings, image)?;
        let adjustment = crate::business_adjustment::Assets::load_with_image(
            index, archive, installer, &strings, image,
        )?;
        let comparison =
            crate::comparison::Assets::load_with_image(index, archive, installer, &strings, image)?;
        let mut skirmish = skirmish_route::Route::new_with_image(
            index, archive, installer, scripts, &strings, executable, image,
        )?;
        skirmish.set_user_data(profile_root.clone());
        Ok(Self {
            skirmish: Some(skirmish),
            multiplayer: Some(multiplayer_route::Route::new_with_image(
                index, archive, installer, scripts, &strings, executable, image,
            )?),
            settings: crate::settings_menu::Assets::load(index, archive, installer, language)?,
            planning: crate::build_view::Assets::load_with_image(
                index, archive, installer, &strings, image,
            )?,
            prompts: crate::prompt::Assets::load(index, archive, installer, &strings, image)?,
            portrait_prompts: crate::prompt::Assets::load_portrait(
                index, archive, installer, &strings, image,
            )?,
            event_list: crate::event_list::Assets::load(index, archive, installer, &strings)?,
            market_share: crate::market_share_panel::Assets::load_with_image(
                index, archive, installer, &strings, image,
            )?,
            stats: crate::stats_panel::Assets::load_with_image(
                index, archive, installer, &strings, image,
            )?,
            cards: crate::card_panel::Assets::load(index, archive, installer, &strings)?,
            business: crate::business_view::Assets::load_with_image(
                index, archive, installer, &strings, image,
            )?,
            auction_notice: crate::auction_notice::Assets::load_with_image(
                index, archive, installer, &strings, image,
            )?,
            auction_panel: crate::auction_panel::Assets::load_with_image(
                index, archive, installer, &strings, image,
            )?,
            notifications: crate::notice_panel::Assets::load_with_image(
                index, archive, installer, &strings, image,
            )?,
            comparison,
            locator,
            adjustment,
            profile,
            catalog,
            scripts_root: scripts.to_path_buf(),
            original_profiles: installer.content_join("profiles"),
            profile_root,
            load,
            base,
            fonts,
            tab,
            labels,
            mode_labels,
            language: strings.iter().map(|s| s.to_vec()).collect(),
            single,
            bounds,
        })
    }
}
/// The main panel's NAME row for a selected profile: 0x4956c0 formats
/// language row 1604, a format with one text slot, with the profile name (0x441150, 0x4e7fe0).
fn name_row_label(strings: &[Vec<u8>], name: &str) -> Vec<u8> {
    let format = strings.get(1604).map_or(&[][..], Vec::as_slice);
    let name = crate::ui::text_field::code_page(name);
    openmt2001::prompt_format::resource(
        format,
        strings,
        &[openmt2001::prompt_format::Argument::Text(&name)],
    )
    .glyphs
}
/// What a key press means to a focused frontend text field.
#[derive(Debug, PartialEq)]
enum FieldKey<'a> {
    Erase,
    Commit,
    Text(&'a str),
}
/// The frontend panels are pointer driven. The window procedure 4c6960 falls
/// back to DefWindowProcA, with no dialog-message or accelerator translation,
/// so there is no Tab or arrow focus movement and no Return/Space button
/// press. The central input handler skips its Escape dispatcher 491720 in UI
/// mode 4, the frontend (4ba6bc). A focused field takes translated characters
/// only (443aa0): Backspace deletes, Return commits and printable bytes
/// append. Ctrl turns letters into control bytes the field rejects, so there
/// is no select-all or paste.
fn field_key(key: &Key, control: bool) -> Option<FieldKey<'_>> {
    match key {
        Key::Named(NamedKey::Backspace) => Some(FieldKey::Erase),
        Key::Named(NamedKey::Enter) => Some(FieldKey::Commit),
        Key::Named(NamedKey::Space) if !control => Some(FieldKey::Text(" ")),
        Key::Character(text) if !control => Some(FieldKey::Text(text)),
        _ => None,
    }
}
fn field_key_event(key: &Key, control: bool, repeat: bool, editing: bool) -> Option<FieldKey<'_>> {
    let action = field_key(key, control)?;
    // 4c6960 forwards repeated WM_CHAR messages to the focused editor
    // (443aa0). Keep all other frontend actions on physical press edges.
    if repeat && (!editing || matches!(action, FieldKey::Commit)) {
        None
    } else {
        Some(action)
    }
}
pub struct Menu {
    ui_tick: u32,
    front_main: front_main::FrontMain,
    pub skirmish: skirmish_route::Route,
    pub multiplayer: multiplayer_route::Route,

    pub settings: crate::settings_menu::View,
    pub settings_audio: crate::settings_menu::Levels,
    profile: crate::profile::Profile,
    pub load: crate::load::Load,
    pub single: crate::singleplayer::SinglePlayer,
    assets: Assets,
    prepared: Option<PreparedScene>,
    pub selected: Option<usize>,
    pub pressed: bool,
    pressed_origin: Option<usize>,
    light_click_target: HeldClick,
    picker_input: PickerInput,
    pointer_position: Option<[f32; 2]>,
    pub pending: Option<usize>,
    desktop_quit: desktop_quit::Modal,
    modal_fade: modal_frame::Fade,
    desktop_exit_requested: bool,
    dirty: bool,
    single_mode: bool,
    network_launch_pending: bool,
    /// Notices about the player's files raised after start, for the window to
    /// show; the ones found at start wait in the profile.
    user_notices: std::cell::RefCell<Vec<String>>,
}
#[derive(Clone, Copy)]
enum MenuCuePage {
    Main,
    Load,
    LoadPrompt,
    DesktopQuit,
    Profile,
    Single,
    SingleMenu,
    ProfileModal,
}
fn generic_cue_target(
    page: MenuCuePage,
    selected: Option<usize>,
    held: bool,
    pending: bool,
    enabled: bool,
) -> Option<(u8, usize)> {
    if !held || pending {
        return None;
    }
    match page {
        MenuCuePage::Main => selected.filter(|&i| i < 7).map(|i| (0, i)),
        MenuCuePage::Load => selected.filter(|&i| i < 3 && enabled).map(|i| (1, i)),
        MenuCuePage::LoadPrompt => selected.filter(|&i| i < 2).map(|i| (2, i)),
        MenuCuePage::DesktopQuit => selected.filter(|&i| i < 2 && enabled).map(|i| (5, i)),
        MenuCuePage::Profile => selected.filter(|&i| i < 4 && enabled).map(|i| (3, i)),
        MenuCuePage::Single => selected.filter(|&i| i < 4 && enabled).map(|i| (4, i)),
        MenuCuePage::SingleMenu => selected.filter(|&i| i < 5).map(|i| (8, i)),
        MenuCuePage::ProfileModal => selected.filter(|&i| i < 2 && enabled).map(|i| (9, i)),
    }
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum PickerControl {
    Row,
    Radio,
    Repeat,
    ScrollArrow(usize),
}
#[derive(Default)]
pub(crate) struct PickerInput {
    radio: Option<(u8, usize)>,
    button_capture: bool,
    repeat_capture: Option<((u8, usize), ui::ButtonRepeat)>,
    scroll_capture: Option<((u8, usize), usize, ui::ButtonRepeat)>,
    track: Option<(u8, usize)>,
}
impl PickerInput {
    pub(crate) fn cancel(&mut self) {
        self.radio = None;
        self.button_capture = false;
        self.repeat_capture = None;
        self.scroll_capture = None;
        self.track = None;
    }
    pub(crate) fn captured(&self) -> bool {
        self.button_capture || self.repeat_capture.is_some() || self.scroll_capture.is_some()
    }
    /// Ordinary visual children retain the dispatcher target without repeating.
    pub(crate) fn retain_button(&mut self, target: bool, sample: bool) -> bool {
        if target && sample && !self.captured() {
            self.button_capture = true;
        }
        self.button_capture
    }
    #[cfg(test)]
    pub(crate) fn sample(
        &mut self,
        target: Option<((u8, usize), PickerControl)>,
        service: bool,
    ) -> bool {
        self.sample_target(target, service, !service).is_some()
    }
    pub(crate) fn sample_target(
        &mut self,
        target: Option<((u8, usize), PickerControl)>,
        service: bool,
        press: bool,
    ) -> Option<(u8, usize)> {
        if self.button_capture {
            return None;
        }
        if let Some((key, repeat)) = &mut self.repeat_capture {
            return (service && repeat.held()).then_some(*key);
        }
        // 0x443350/0x443360 keep the pressed arrow's counter running.
        // 0x432360 admits its pulse over either arrow of the same scrollbar.
        if let Some((key, scrollbar, repeat)) = &mut self.scroll_capture {
            let pulse = service && repeat.held();
            return (pulse
                && target.is_some_and(|((page, _), kind)| {
                    page == key.0 && kind == PickerControl::ScrollArrow(*scrollbar)
                }))
            .then_some(*key);
        }
        // 0x43c8e0 dispatches a press or held service, never physical motion.
        if !press && !service {
            return None;
        }
        let previous = self.radio;
        self.radio = target
            .filter(|(_, kind)| *kind == PickerControl::Radio)
            .map(|(key, _)| key);
        let (key, kind) = target?;
        let pulse = match kind {
            PickerControl::Row => service,
            PickerControl::Radio => previous != Some(key),
            PickerControl::ScrollArrow(scrollbar) => {
                let mut repeat = ui::ButtonRepeat::default();
                repeat.press();
                self.scroll_capture = Some((key, scrollbar, repeat));
                true
            }
            PickerControl::Repeat => {
                let mut repeat = ui::ButtonRepeat::default();
                repeat.press();
                self.repeat_capture = Some((key, repeat));
                true
            }
        };
        pulse.then_some(key)
    }
}
#[derive(Default)]
struct HeldClick {
    target: Option<(u8, usize)>,
    captured: bool,
}
fn held_entry_click(
    last: &mut HeldClick,
    target: Option<(u8, usize)>,
    held: bool,
    capture: bool,
) -> bool {
    if !held {
        *last = HeldClick::default();
        return false;
    }
    if last.captured {
        return false;
    }
    let play = target.is_some() && target != last.target;
    last.target = target;
    last.captured = capture && target.is_some();
    play
}
fn release_activates(held: bool, origin: Option<usize>, selected: Option<usize>) -> bool {
    held && origin == selected && selected.is_some()
}
fn release_activates_without_track(
    held: bool,
    origin: Option<usize>,
    selected: Option<usize>,
    retained_track: bool,
) -> bool {
    release_activates(held, origin, selected) && !retained_track
}
fn main_button_state(
    held: bool,
    origin: Option<usize>,
    selected: Option<usize>,
    i: usize,
) -> State {
    let hover = selected == Some(i);
    State {
        // 443360 event5 held entry sets +0x330, but only event4 sets +0x334.
        flag_330: held && hover,
        flag_334: held && origin == Some(i) && hover,
        flag_335: hover,
        flag_333: false,
    }
}
impl Menu {
    pub(crate) fn apply_board(
        &mut self,
        board: &openmt2001::packed_language::PackedLanguage,
        blocks: &[openmt2001::board::Block],
    ) -> Result<(), String> {
        crate::board_selection::overlay(&mut self.assets.language, board)?;
        self.load.apply_board(board)?;
        self.single.apply_board_language(&self.assets.language)?;
        self.skirmish.apply_board(board, &self.assets.language)?;
        self.multiplayer.apply_board(board, &self.assets.language)?;
        self.assets.locator.apply_board(board, blocks)?;
        self.assets.planning.apply_board(board)?;
        self.assets.prompts.apply_board(board)?;
        self.assets.event_list.apply_board(board)?;
        self.assets.stats.apply_board(board)?;
        self.assets.market_share.apply_board(board)?;
        self.assets.cards.apply_board(board)?;
        self.assets.business.apply_board(board)?;
        self.assets.auction_notice.apply_board(board)?;
        self.assets.auction_panel.apply_board(board)?;
        self.assets.notifications.apply_board(board)?;
        self.assets.comparison.apply_board(board)?;
        self.assets.adjustment.apply_board(board)?;
        self.dirty = true;
        Ok(())
    }

    fn main_panel_shown(&self) -> bool {
        !self.profile.visible
            && !self.load.visible
            && !self.single.visible
            && !self.single_mode
            && self.settings.page.is_none()
            && !self.skirmish.visible()
            && !self.multiplayer.visible
            && self.pending.is_none()
            && !self.desktop_exit_requested
    }
    fn sync_main_panel(&mut self) {
        self.front_main.shown(self.main_panel_shown());
    }
    pub(crate) fn attract_event1(&mut self) -> bool {
        self.sync_main_panel();
        self.front_main.event1()
    }
    pub(crate) fn suspend_attract(&mut self) {
        self.front_main.shown(false);
    }
    pub(crate) fn take_credits(&mut self) -> bool {
        self.settings.take_credits()
    }
    pub(crate) fn return_from_attract(&mut self) {
        self.front_main.shown(false);
        self.cancel_input();
        self.selected = None;
        self.sync_main_panel();
        self.dirty = true;
    }
    // Retained single-mode background is valid while SinglePlayer owns hit/draw.
    #[cfg(test)]
    pub(crate) fn participant_test_single_mode_background(&self) -> bool {
        self.single_mode
    }
    #[cfg(test)]
    pub(crate) fn participant_test_named_profile(&mut self, name: &str) {
        self.profile.store.names = vec![name.into()];
        self.profile.store.current = Some(0);
        self.profile.visible = false;
    }
    /// Whether the main page or an Options screen is showing with nothing
    /// modal over it, so the Engine Settings button belongs on screen. Every
    /// other menu screen (profile, load, single player, multiplayer, skirmish,
    /// the quit prompt) leaves its own layout alone.
    pub(crate) fn offers_engine_settings(&self) -> bool {
        if self.desktop_exit_requested
            || self.desktop_quit.active()
            || self.pending.is_some()
            || self.is_editing()
            || self.multiplayer.visible
        {
            return false;
        }
        if self.settings.page.is_some() {
            return true;
        }
        !(self.skirmish.visible()
            || self.single.visible
            || self.load.visible
            || self.profile.visible
            || self.single_mode)
    }
    pub fn desktop_quit_active(&self) -> bool {
        self.desktop_quit.active()
    }
    pub fn desktop_input_blocked(&self) -> bool {
        self.desktop_quit.active()
            || self.desktop_exit_requested
            || self.profile.visible && self.profile.prompt_pending()
    }
    pub fn desktop_right_button(&mut self, down: bool) {
        self.desktop_quit.right(down);
        self.profile.prompt_right(down);
        self.multiplayer.join_right_button(down);
    }
    /// Before a city, App delivers each owed50Hz central timer update,
    /// independently of redraws. Current/previous samples persist across ticks.
    pub fn desktop_ui_event1(&mut self, sample: desktop_quit::Sample, before_session: bool) {
        // Before a Session exists, the frontend's event1 is the UI tick
        // producer. Keep a retained counter rather than sampling wall time.
        if before_session {
            self.observe_ui_tick(self.ui_tick.wrapping_add(1));
        }
        if !self.desktop_quit.active() && self.settings.page.is_some() {
            self.settings.drag(
                &self.assets.settings,
                self.pointer_position,
                &mut self.settings_audio,
            );
        }
        self.service_picker_controls(true, false);
        self.skirmish.service_held();
        self.multiplayer.service_held();
        self.skirmish.advance_highlight();
        self.multiplayer.advance_highlight();
        if !self.desktop_quit.active() && self.multiplayer.visible {
            self.multiplayer.join_ui_event1(sample);
        }
        if self.single.advance_highlight() {
            self.dirty = true;
        }
        let edges = self.desktop_quit.event1(sample);
        for (button, edge) in edges.into_iter().enumerate() {
            if edge && self.desktop_quit.active() {
                self.desktop_reply(button);
            }
        }
        if !self.desktop_quit.active() && self.profile.visible && self.profile.ui_event1(sample) {
            self.selected = None;
            self.dirty = true;
        }
        if !self.desktop_quit.active() && self.load.visible && self.load.ui_event1(sample) {
            self.selected = None;
            self.dirty = true;
        }
        if !self.desktop_quit.active()
            && self.load.visible
            && self.pressed
            && !self.picker_input.captured()
            && self.picker_input.track.is_none()
            && let Some(point) = self.pointer_position
            && self.load.held_pointer(None, point)
        {
            self.dirty = true;
        }
        if self.modal_fade.advance(self.frontend_modal_open()) {
            self.dirty = true;
        }
    }
    fn frontend_modal_open(&self) -> bool {
        self.desktop_quit.active()
            || self.profile.visible && self.profile.modal_open()
            || self.load.visible && self.load.prompt_pending()
            || self.multiplayer.visible
                && (self.multiplayer.notice.is_some()
                    || self.multiplayer.join_presentation().is_some())
    }
    fn desktop_reply(&mut self, button: usize) {
        let exit = &mut self.desktop_exit_requested;
        self.desktop_quit.reply_with(button, |_, reply| {
            //495670: release blocking first (Modal), then index0 requests
            // orderly exit. Optional original8aaa24 object is not modeled.
            if reply.button == 0 {
                *exit = true;
            }
        });
        self.dirty = true;
    }
    pub fn take_desktop_exit(&mut self) -> bool {
        std::mem::take(&mut self.desktop_exit_requested)
    }
    pub fn cancel_input(&mut self) {
        if self.desktop_quit.active() {
            self.pointer_position = None;
        }
        self.desktop_quit.cancel_pointer();
        self.profile.cancel_input();
        self.settings.cancel_input();
        self.skirmish.cancel_input();
        self.multiplayer.cancel_input();
        self.pressed = false;
        self.pressed_origin = None;
        self.light_click_target = HeldClick::default();
        self.picker_input.cancel();
    }
    pub fn settings_snapshot(&self) -> crate::profile_settings::Snapshot {
        crate::profile_settings::Snapshot {
            audio: self.settings_audio,
            graphics: self.settings.graphics,
            gameplay: self.settings.gameplay,
        }
    }

    /// V2-owned Options record for the active player, keyed by the same
    /// reversible profile identity as campaign progress.
    pub fn current_settings_path(&self) -> Option<std::path::PathBuf> {
        let name = self.profile.store.current_code_page()?;
        Some(crate::profile_settings::profile_path(
            &self.assets.profile_root,
            &name,
        ))
    }

    pub(super) fn load_selected_settings(
        &self,
    ) -> Result<crate::profile_settings::Snapshot, String> {
        let Some(path) = self.current_settings_path() else {
            return Ok(crate::profile_settings::Snapshot::default());
        };
        let Some(name) = self
            .profile
            .store
            .current
            .and_then(|i| self.profile.store.names.get(i))
        else {
            return Ok(crate::profile_settings::Snapshot::default());
        };
        let (snapshot, notice) = crate::profile_settings::Snapshot::load_or_keep(
            &path,
            &self.assets.original_profiles,
            name,
        );
        if let Some(text) = notice {
            self.post_user_notice(text);
        }
        Ok(snapshot)
    }

    pub fn current_save_root(&self) -> Option<std::path::PathBuf> {
        let name = self.profile.store.current_code_page()?;
        Some(crate::save_menu::selected_profile_root(
            &self.assets.profile_root,
            &name,
        ))
    }

    /// Reopen the selected V2 campaign record after a finished result scene.
    pub fn refresh_campaign(&mut self) -> Result<(), String> {
        self.single.reload_progress()?;
        self.dirty = true;
        Ok(())
    }
    /// The Multi-Player entry: the session list for the selected profile, or
    /// the profile chooser when no profile is selected yet.
    fn open_multiplayer(&mut self) {
        if let Some(name) = self.profile.store.current_code_page() {
            let name = name.as_slice();
            let token = self.token_or_keep(name);
            self.multiplayer.open(
                self.assets.catalog.clone(),
                name,
                token,
                crate::save_menu::selected_profile_root(&self.assets.profile_root, name),
            );
        } else {
            self.profile.open_selection();
        }
    }
    ///49e630 returns the stopped graph to scenarios or the main menu; an
    /// abandoned tutorial reopens the tutorial picker (4ba334).
    pub fn finish_result(&mut self, target: crate::live_host::ResultMenu) -> Result<(), String> {
        self.front_main.shown(false);
        self.skirmish.finish(None);
        self.load.visible = false;
        self.profile.visible = false;
        self.single.visible = false;
        self.single_mode = false;
        self.pending = None;
        self.selected = None;
        self.pressed = false;
        self.pressed_origin = None;
        use crate::live_host::ResultMenu;
        if matches!(
            target,
            ResultMenu::Scenarios | ResultMenu::Tutorials | ResultMenu::Custom
        ) {
            let current = self.profile.store.current.ok_or("Result profile missing")?;
            let name = &self.profile.store.names[current];
            let path = crate::campaign_store::profile_path(
                &self.assets.profile_root,
                &crate::ui::text_field::code_page(name),
            );
            let catalog = self.campaign_progress(&path);
            if target == ResultMenu::Tutorials {
                self.single.open_tutorial(name, catalog, path);
            } else if target == ResultMenu::Custom {
                self.single
                    .open_custom(name, catalog, path, self.assets.scripts_root.clone());
            } else {
                self.single.open(false, name, catalog, path);
            }
            self.single_mode = true;
        }
        if target == ResultMenu::Sessions {
            // 4ba313..4ba385: a network game ends on the session list (0x86da48).
            self.open_multiplayer();
        }
        self.dirty = true;
        Ok(())
    }
    pub fn planning_assets(&self) -> &crate::build_view::Assets {
        &self.assets.planning
    }
    pub fn event_list_assets(&self) -> &crate::event_list::Assets {
        &self.assets.event_list
    }
    pub fn market_share_assets(&self) -> &crate::market_share_panel::Assets {
        &self.assets.market_share
    }
    pub fn stats_assets(&self) -> &crate::stats_panel::Assets {
        &self.assets.stats
    }
    pub fn prompt_assets(&self) -> &crate::prompt::Assets {
        &self.assets.portrait_prompts
    }
    /// prompt_panel.tm, the mesh of the shared portrait-free 88c0d4 owner.
    pub fn frontend_prompt_assets(&self) -> &crate::prompt::Assets {
        &self.assets.prompts
    }
    pub fn card_assets(&self) -> &crate::card_panel::Assets {
        &self.assets.cards
    }
    pub fn auction_notice_assets(&self) -> &crate::auction_notice::Assets {
        &self.assets.auction_notice
    }
    #[cfg(test)]
    pub fn auction_input_test_assets(&mut self) -> &mut crate::auction_panel::Assets {
        &mut self.assets.auction_panel
    }
    pub fn auction_panel_assets(&self) -> &crate::auction_panel::Assets {
        &self.assets.auction_panel
    }
    pub fn notification_assets(&self) -> &crate::notice_panel::Assets {
        &self.assets.notifications
    }
    pub fn comparison_assets(&self) -> &crate::comparison::Assets {
        &self.assets.comparison
    }
    #[cfg(test)]
    pub fn business_caption_test_assets(&mut self) -> &mut crate::business_view::Assets {
        &mut self.assets.business
    }
    pub fn business_assets(&self) -> &crate::business_view::Assets {
        &self.assets.business
    }
    pub fn adjustment_assets(&self) -> &crate::business_adjustment::Assets {
        &self.assets.adjustment
    }
    pub fn update_city_header(&mut self, display: [u32; 2]) -> bool {
        // The business panel is prepared every frame and shares this display update.
        self.assets.business.update_display(display);
        self.assets.locator.update_city_header(display)
    }
    #[cfg(test)]
    pub fn locator_caption_test_assets(&mut self) -> &mut crate::locator::Assets {
        &mut self.assets.locator
    }
    pub fn locator_assets(&self) -> &crate::locator::Assets {
        &self.assets.locator
    }
    pub fn validate_inspection_names(
        &self,
        scene: &openmt2001::render_scene::Scene,
    ) -> Result<(), String> {
        self.validate_inspection_building_names(&scene.inspection_buildings)
    }
    pub fn validate_inspection_building_names(
        &self,
        buildings: &[openmt2001::render_scene::InspectionBuilding],
    ) -> Result<(), String> {
        for business in buildings.iter().filter_map(|b| b.business()) {
            self.assets
                .language
                .get(business.name_text_id as usize)
                .ok_or("saved business name leaves original language table")?;
        }
        Ok(())
    }
    pub fn new(mut assets: Assets) -> Self {
        if let Some(route) = &mut assets.multiplayer
            && let Some(bounds) = assets.prompts.frontend_dialog_buttons(1).first()
        {
            route.configure_join_button(*bounds);
        }
        Self {
            ui_tick: 0,
            front_main: Default::default(),
            skirmish: assets.skirmish.take().unwrap(),
            multiplayer: assets.multiplayer.take().unwrap(),

            settings: Default::default(),
            settings_audio: Default::default(),
            profile: assets.profile.take().unwrap(),
            load: assets.load.take().unwrap(),
            single: assets.single.take().unwrap(),
            assets,
            prepared: None,
            selected: None,
            pressed: false,
            pressed_origin: None,
            light_click_target: HeldClick::default(),
            picker_input: Default::default(),
            pointer_position: None,
            pending: None,
            desktop_quit: Default::default(),
            modal_fade: Default::default(),
            desktop_exit_requested: false,
            dirty: true,
            single_mode: false,
            network_launch_pending: false,
            user_notices: Default::default(),
        }
    }
    /// Tells the player something about their own files (see `user_files`):
    /// the window shows it over the current screen. Said once.
    pub(crate) fn post_user_notice(&self, text: String) {
        let mut posted = self.user_notices.borrow_mut();
        if !posted.contains(&text) {
            posted.push(text);
        }
    }
    /// The campaign progress of the player at `path`, for opening a Single
    /// Player screen. Damaged progress is kept aside and said so on screen.
    fn campaign_progress(&self, path: &Path) -> openmt2001::level_catalog::Catalog {
        let (catalog, notice) =
            crate::campaign_store::load_progress_or_keep(&self.assets.catalog, path);
        if let Some(text) = notice {
            self.post_user_notice(text);
        }
        catalog
    }
    /// The token the player chose, for opening Skirmish; a token file that
    /// cannot be read is kept aside and said so on screen.
    fn token_or_keep(&self, name: &[u8]) -> usize {
        let (token, notice) =
            preferred_token::load_or_keep(&preferred_token::path(&self.assets.profile_root, name));
        if let Some(text) = notice {
            self.post_user_notice(text);
        }
        token
    }
    /// The next notice about the player's files that the window has not shown.
    pub(crate) fn take_user_notice(&mut self) -> Option<String> {
        if !self.profile.notices.is_empty() {
            return Some(self.profile.notices.remove(0));
        }
        if !self.single.notices.is_empty() {
            return Some(self.single.notices.remove(0));
        }
        // Single Player logs its failures and draws nothing: say them.
        if let Some(detail) = self.single.message.take() {
            return Some(openmt2001::user_files::scenario_failed(&detail));
        }
        if !self.load.notices.is_empty() {
            return Some(self.load.notices.remove(0));
        }
        if !self.skirmish.user_notices.is_empty() {
            return Some(self.skirmish.user_notices.remove(0));
        }
        if !self.multiplayer.user_notices.is_empty() {
            return Some(self.multiplayer.user_notices.remove(0));
        }
        let mut posted = self.user_notices.borrow_mut();
        (!posted.is_empty()).then(|| posted.remove(0))
    }
    /// Queue a plain-words network notice (title and text) to show once the
    /// menu is visible.
    pub(crate) fn post_network_notice(&mut self, notice: (&'static str, String)) {
        self.multiplayer.notices.push(notice);
    }
    /// The next plain-words notice from the network game screens (title and
    /// text) that the window has not shown.
    pub(crate) fn take_network_notice(&mut self) -> Option<(&'static str, String)> {
        let notices = &mut self.multiplayer.notices;
        (!notices.is_empty()).then(|| notices.remove(0))
    }
    pub fn select(&mut self, selected: Option<usize>, pressed: bool) {
        if self.load.visible
            && let Some(i) = selected
        {
            self.load.reveal(i);
        }
        if self.profile.visible
            && let Some(index) = selected
        {
            self.profile.reveal(index);
        }
        if self.selected != selected || self.pressed != pressed {
            self.selected = selected;
            self.pressed = pressed;
            self.dirty = true;
        }
    }
    pub(crate) fn launch_multiplayer(&mut self, options: crate::multiplayer_launch::Options) {
        self.network_launch_pending = options.mode.is_some();
        self.multiplayer.configure_launch(options);
        if self.network_launch_pending
            && self.profile.store.current.is_none()
            && !self.profile.visible
        {
            self.profile.open_selection();
        }
        self.resume_network_launch();
    }
    fn resume_network_launch(&mut self) {
        if self.network_launch_pending && !self.profile.visible {
            self.network_launch_pending = false;
            if self.profile.store.current.is_some() {
                self.selected = Some(3);
                self.activate();
            }
        }
    }
    pub fn pointer(&mut self, p: [f32; 2]) {
        if self.desktop_exit_requested {
            return;
        }
        self.pointer_position = Some(p);
        if self.desktop_quit.active() {
            self.desktop_quit.cursor(p);
            return; // never mutate the menu selection behind the modal
        }
        if self.multiplayer.visible {
            self.multiplayer.pointer(p);
            self.select(self.multiplayer.hit(p), self.pressed);
            return;
        }
        if self.skirmish.visible() {
            self.skirmish.pointer(p);
        }
        if self.settings.page.is_some() {
            self.settings
                .drag(&self.assets.settings, Some(p), &mut self.settings_audio);
            return;
        }
        self.load.pointer(p);
        self.profile.pointer(p);
        self.single.pointer(p);
        self.select(self.hit(p), self.pressed);
        self.service_picker_controls(false, false);
    }
    fn picker_target(&self) -> Option<((u8, usize), PickerControl)> {
        if self.pending.is_some()
            || self.desktop_input_blocked()
            || self.settings.page.is_some()
            || self.multiplayer.visible
            || self.skirmish.visible()
        {
            return None;
        }
        if self.picker_input.track.is_some() {
            return None;
        }
        let i = self.pointer_position.and_then(|p| self.hit(p))?;
        if self.single.visible {
            self.single.held_control(i).map(|kind| ((7, i), kind))
        } else if self.load.visible {
            self.load
                .scroll_arrow_bar(i)
                .map(|bar| ((13, i), PickerControl::ScrollArrow(bar)))
        } else if self.profile.visible {
            self.profile
                .scroll_arrow(i)
                .then_some(((6, i), PickerControl::ScrollArrow(0)))
        } else {
            None
        }
    }
    fn service_picker_controls(&mut self, service: bool, press: bool) {
        if !self.pressed {
            self.picker_input.cancel();
            return;
        }
        let ordinary_button = self
            .pointer_position
            .and_then(|p| self.hit(p))
            .is_some_and(|i| {
                if self.single.visible {
                    self.single.generic_click_enabled(i) && self.single.held_control(i).is_none()
                } else if self.load.visible {
                    i < 3 && self.load.generic_button_enabled(i)
                } else if self.profile.visible {
                    i < 4
                } else {
                    false
                }
            });
        if self.picker_input.track.is_none()
            && !self.profile.list_captured()
            && self
                .picker_input
                .retain_button(ordinary_button, press || service)
        {
            return;
        }
        if self.profile.visible
            && self.picker_input.scroll_capture.is_none()
            && self.picker_input.track.is_none()
        {
            if service {
                let hit = self.pointer_position.and_then(|p| self.hit(p));
                self.dirty |= self.profile.list_mouse(true, hit);
            }
            if self.profile.list_captured() {
                return;
            }
        }
        // 0x432360/0x432980 capture a track on its first held sample.
        if service && self.picker_input.scroll_capture.is_none() {
            if self.picker_input.track.is_none() {
                let hit = self.pointer_position.and_then(|p| self.hit(p));
                self.picker_input.track = if self.load.visible && self.load.is_scroll_track(hit) {
                    hit.map(|i| (13, i))
                } else if self.profile.visible && self.profile.is_scroll_track(hit) {
                    hit.map(|i| (6, i))
                } else if self.single.visible && self.single.is_scroll_track(hit) {
                    hit.map(|i| (7, i))
                } else {
                    None
                };
            }
            if let Some((page, i)) = self.picker_input.track
                && let Some(point) = self.pointer_position
            {
                self.dirty |= match page {
                    13 => self.load.drag_track(Some(i), point),
                    6 => self.profile.drag_track(Some(i), point),
                    _ => self.single.drag_track(Some(i), point),
                };
            }
        }
        let target = self.picker_target();
        if let Some((page, i)) = self.picker_input.sample_target(target, service, press) {
            match page {
                6 => self.profile.activate(i),
                13 => self.load.activate(i),
                _ => self.single.activate(i),
            }
            self.dirty = true;
        }
    }
    /// 0x443350/0x443360 retain an admitted visual child until release.
    /// Difficulty image triggers use their separate noncapturing entry latch.
    pub fn light_click_on_held_entry(&mut self) -> bool {
        if self.desktop_exit_requested {
            return false;
        }
        if self.desktop_quit.active() {
            // Original visual-child vtable5259a4 routes its event slot+0x18 to443360.
            let target = generic_cue_target(
                MenuCuePage::DesktopQuit,
                self.assets.prompts.desktop_quit_hit(&self.desktop_quit),
                self.desktop_quit.left_held(),
                false,
                true,
            );
            return held_entry_click(
                &mut self.light_click_target,
                target,
                self.desktop_quit.left_held(),
                true,
            );
        }
        if self.multiplayer.visible || self.skirmish.visible() {
            let target = self
                .pointer_position
                .and_then(|p| {
                    if self.multiplayer.visible {
                        self.multiplayer.click_target(p).map(|i| (10, i))
                    } else {
                        self.skirmish.click_target(p).map(|i| (11, i))
                    }
                })
                .filter(|_| self.pressed && self.pending.is_none());
            let capture = self.pointer_position.is_none_or(|p| {
                if self.multiplayer.visible {
                    self.multiplayer.click_captures(p)
                } else {
                    self.skirmish.click_captures(p)
                }
            });
            return held_entry_click(&mut self.light_click_target, target, self.pressed, capture);
        }
        if self.profile.visible && self.profile.prompt_pending() {
            let target = self
                .pointer_position
                .and_then(|p| self.hit(p))
                .filter(|_| self.profile.prompt_controls().left_held())
                .map(|i| (12, i));
            return held_entry_click(
                &mut self.light_click_target,
                target,
                self.profile.prompt_controls().left_held(),
                true,
            );
        }
        if self.picker_input.track.is_some() || self.profile.list_captured() {
            return false;
        }
        if self.settings.page.is_some() {
            return self
                .settings
                .pointer_click_cue(&self.assets.settings, self.pointer_position);
        }
        let page = if self.load.visible {
            if self.load.prompt_pending() {
                MenuCuePage::LoadPrompt
            } else {
                MenuCuePage::Load
            }
        } else if self.profile.visible {
            if self.profile.name.is_some() {
                MenuCuePage::ProfileModal
            } else {
                MenuCuePage::Profile
            }
        } else if self.single.visible {
            MenuCuePage::Single
        } else if self.single_mode {
            MenuCuePage::SingleMenu
        } else {
            MenuCuePage::Main
        };
        let enabled = self.selected.is_some_and(|i| match page {
            MenuCuePage::Load => self.load.generic_button_enabled(i),
            MenuCuePage::Profile => self.profile.generic_button_enabled(i),
            MenuCuePage::ProfileModal => self.profile.modal_button_enabled(i),
            MenuCuePage::Single => self.single.generic_click_enabled(i),
            _ => false,
        });
        let capture = !self
            .picker_target()
            .is_some_and(|(_, kind)| kind == PickerControl::Radio);
        let target = self
            .picker_target()
            .filter(|(_, kind)| {
                *kind != PickerControl::Row && self.pressed && self.pending.is_none()
            })
            .map(|(key, _)| key)
            .or_else(|| {
                generic_cue_target(
                    page,
                    self.selected,
                    self.pressed,
                    self.pending.is_some(),
                    enabled,
                )
            });
        held_entry_click(&mut self.light_click_target, target, self.pressed, capture)
    }
    /// Bounded original button hover. Query the actual pointer, never keyboard selection.
    pub fn enabled_cursor_hover(&self) -> bool {
        if self.desktop_exit_requested {
            return false;
        }
        let Some(p) = self.pointer_position else {
            return false;
        };
        // Authentic quit owns hover BEFORE the background/pending gates.
        if self.desktop_quit.active() {
            return self
                .assets
                .prompts
                .desktop_quit_hit(&self.desktop_quit)
                .is_some();
        }
        if self.profile.visible && self.profile.prompt_pending() {
            return self.hit(p).is_some();
        }
        // Placeholder overlays do not expose the background menu's hit regions.
        if self.pending.is_some() {
            return false;
        }
        if self.multiplayer.visible {
            return self.multiplayer.hit(p).is_some();
        }
        if let Some(page) = self.settings.page {
            return !self.desktop_quit.blocked_by_right()
                && self
                    .assets
                    .settings
                    .action_cursor_hover(page, Some(p), true);
        }
        if self.single.visible {
            return self.single.enabled_cursor_hover(p);
        }
        if self.skirmish.visible() {
            return self.skirmish.hit(p).is_some();
        }
        if self.profile.visible {
            return self
                .profile
                .name_cursor_hover(p, self.pressed || self.desktop_quit.blocked_by_right())
                || self.profile.action_cursor_hover(p);
        }
        if self.single_mode {
            return false;
        }
        if self.load.visible {
            if self.load.prompt_pending() {
                return self.hit(p).is_some();
            }
            // Load/Delete/Back use the existing disabled-state admission. List and
            // slider widgets need their own original cursor policy before inclusion.
            return self
                .load
                .hit(p)
                .is_some_and(|i| i < 3 && self.load.generic_button_enabled(i));
        }
        self.hit(p).is_some()
    }
    fn mode_available(&self, index: usize) -> bool {
        mode_available(&self.assets.catalog, index)
    }
    pub fn hit(&self, p: [f32; 2]) -> Option<usize> {
        if self.desktop_exit_requested {
            return None;
        }
        if self.desktop_quit.active() {
            return self
                .assets
                .prompts
                .desktop_quit_hit_at(p, self.desktop_quit.blocked_by_right());
        }
        if self.multiplayer.visible {
            return self.multiplayer.hit(p);
        }
        if self.skirmish.visible() {
            return self.skirmish.hit(p);
        }
        if self.single.visible {
            return self.single.hit(p);
        }
        if self.load.visible {
            if self.load.delete_prompt().is_some() {
                // The portrait-free 88c0d4 owner, shifted with its buttons.
                return self.assets.prompts.frontend_dialog_hit_at(p, false, 2);
            }
            if self.load.prompt_pending() {
                return self
                    .assets
                    .prompts
                    .dialog_buttons(self.load.count())
                    .iter()
                    .position(|bounds| {
                        p[0] >= bounds[0]
                            && p[0] <= bounds[2]
                            && p[1] >= bounds[1]
                            && p[1] <= bounds[3]
                    });
            }
            return self.load.hit(p);
        }
        if self.profile.visible {
            if self.profile.prompt_pending() {
                return self.assets.prompts.frontend_dialog_hit_at(
                    p,
                    self.profile.prompt_controls().blocked_by_right(),
                    self.profile.count(),
                );
            }
            return self.profile.hit(p);
        }
        (if self.single_mode {
            &self.assets.bounds[1..6]
        } else {
            &self.assets.bounds[..]
        })
        .iter()
        .position(|&[l, t, r, b]| p[0] >= l && p[0] <= r && p[1] >= t && p[1] <= b)
        .filter(|&i| !self.single_mode || self.mode_available(i))
    }
    #[cfg(test)]
    pub fn mouse_button(&mut self, pressed: bool) {
        self.mouse_button_with_participant_press(pressed, false);
    }
    /// `participant_down` belongs to THIS App MouseInput event. Legacy callers
    /// keep generic release activation and cannot manufacture portrait input.
    pub(crate) fn mouse_button_with_participant_press(
        &mut self,
        pressed: bool,
        participant_down: bool,
    ) {
        self.mouse_button_inner(pressed, participant_down);
        self.sync_main_panel();
    }
    fn mouse_button_inner(&mut self, pressed: bool, participant_down: bool) {
        let retained_track = self.picker_input.track.is_some() || self.profile.list_captured();
        if !pressed {
            self.picker_input.cancel();
            self.light_click_target = HeldClick::default();
        }
        if self.desktop_exit_requested {
            return;
        }
        if self.desktop_quit.active() {
            let hit = self.assets.prompts.desktop_quit_hit(&self.desktop_quit);
            if let Some(button) = self.desktop_quit.left(pressed, hit) {
                self.desktop_reply(button);
            }
            return;
        }
        if self.profile.visible && self.profile.prompt_pending() {
            let hit = self.pointer_position.and_then(|p| self.hit(p));
            if self.profile.prompt_mouse(pressed, hit) {
                self.selected = None;
            }
            self.dirty = true;
            return;
        }
        if self.multiplayer.visible {
            self.multiplayer.mouse(self.pointer_position, pressed);
            self.pressed = pressed;
            self.dirty = true;
            return;
        }
        if self.skirmish.visible() {
            self.skirmish.mouse(self.pointer_position, pressed);
            self.pressed = pressed;
            self.dirty = true;
            return;
        }
        if self.settings.page.is_some() {
            self.settings.mouse(
                &self.assets.settings,
                self.pointer_position,
                pressed,
                &mut self.settings_audio,
            );
            if self.settings.take_reset()
                && let Some(name) = self.profile.store.current_code_page()
                && let Err(error) = preferred_token::reset(&self.assets.profile_root, &name)
            {
                eprintln!("Preferred token reset failed: {error}");
            }
            return;
        }
        if pressed
            && participant_down
            && self.single.visible
            && !self.profile.visible
            && !self.load.visible
            && self.pending.is_none()
            && !self.skirmish.visible()
            && let Some(point) = self.pointer_position
            && self
                .single
                .inspect_participant_press(point, self.desktop_quit.blocked_by_right())
        {
            self.dirty = true;
        }
        // A panel transition can change the hit target without a CursorMoved event.
        if pressed && let Some(point) = self.pointer_position {
            self.select(self.hit(point), false);
        }
        let profile_row = self.profile.visible && self.profile.is_list_row(self.selected);
        if !pressed {
            self.profile.list_mouse(false, self.selected);
        }
        if profile_row {
            self.dirty = true;
        }
        if pressed {
            self.pressed_origin = self.selected;
        } else if !profile_row
            && !(self.load.visible && self.load.is_scroll_track(self.selected)
                || self.profile.visible && self.profile.is_scroll_track(self.selected)
                || self.single.visible && self.single.is_scroll_track(self.selected))
            && self.picker_target().is_none()
            && !(self.load.visible && self.load.is_list_row(self.selected))
            && release_activates_without_track(
                self.pressed,
                self.pressed_origin,
                self.selected,
                retained_track,
            )
        {
            self.activate();
        }
        self.select(self.selected, pressed);
        self.service_picker_controls(false, pressed);
    }
    /// Controller `B` ("Back"): invokes the active frontend screen's native
    /// Back/Cancel action one level at a time.
    pub fn back(&mut self) {
        if self.desktop_quit.active() {
            self.desktop_reply(1);
            return;
        }
        if self.desktop_input_blocked() {
            return;
        }
        if self.multiplayer.visible {
            self.multiplayer.back();
        } else if self.skirmish.visible() {
            self.skirmish.back();
        } else if self.settings.page.is_some() {
            self.settings.back();
        } else if self.single.visible {
            self.single.back();
        } else if self.load.visible {
            self.load.back();
        } else if self.profile.visible {
            self.profile.back();
        } else if self.single_mode {
            self.single_mode = false;
            self.selected = None;
        }
        self.dirty = true;
        self.sync_main_panel();
    }
    pub fn activate(&mut self) {
        self.activate_inner();
        self.sync_main_panel();
    }
    fn activate_inner(&mut self) {
        if self.desktop_input_blocked() {
            return;
        }
        // Multiplayer and Skirmish take their clicks in their own mouse paths.
        if self.multiplayer.visible {
            return;
        }
        if self.skirmish.visible() || self.settings.page.is_some() {
            return;
        }
        if self.single.visible {
            if let Some(i) = self.selected {
                let count = self.single.count();
                self.single.activate(i);
                if count != self.single.count() || !self.single.visible {
                    self.selected = None;
                }
                self.dirty = true;
            }
            return;
        }
        if self.single_mode {
            if self.selected.is_some_and(|i| !self.mode_available(i)) {
                self.selected = None;
                return;
            }
            match self.selected {
                Some(4) => {
                    self.single_mode = false;
                    self.selected = None;
                }
                Some(1) => {
                    if let Some(name) = self.profile.store.current_code_page() {
                        let name = name.as_slice();
                        let path =
                            crate::campaign_store::profile_path(&self.assets.profile_root, name);
                        let catalog = self.campaign_progress(&path);
                        let token = self.token_or_keep(name);
                        let result = self.skirmish.open(
                            catalog,
                            name,
                            token,
                            crate::save_menu::selected_profile_root(
                                &self.assets.profile_root,
                                name,
                            ),
                        );
                        if let Err(error) = result {
                            skirmish_route::fail(error);
                        }
                    } else {
                        self.single_mode = false;
                        self.profile.open_selection();
                    }
                    self.selected = None;
                }
                Some(i @ (0 | 2 | 3)) => {
                    if let Some(current) = self.profile.store.current {
                        let name = &self.profile.store.names[current];
                        let path = crate::campaign_store::profile_path(
                            &self.assets.profile_root,
                            &crate::ui::text_field::code_page(name),
                        );
                        let catalog = self.campaign_progress(&path);
                        if i == 3 {
                            self.single.open_custom(
                                name,
                                catalog,
                                path,
                                self.assets.scripts_root.clone(),
                            );
                        } else {
                            self.single.open(i == 2, name, catalog, path);
                        }
                        self.selected = None;
                    } else {
                        self.single_mode = false;
                        self.profile.open_selection();
                        self.selected = None;
                    }
                }
                Some(_) => self.pending = Some(2),
                None => (),
            }
            self.dirty = true;
            return;
        }
        if self.selected == Some(1) && !self.profile.visible && !self.load.visible {
            if let Some(current) = self.profile.store.current {
                let name = &self.profile.store.names[current];
                let path = crate::campaign_store::profile_path(
                    &self.assets.profile_root,
                    &crate::ui::text_field::code_page(name),
                );
                let catalog = self.campaign_progress(&path);
                self.single.open_tutorial(name, catalog, path);
            } else {
                self.profile.open_selection();
            }
            self.selected = None;
            self.dirty = true;
            return;
        }
        if self.selected == Some(2) && !self.profile.visible && !self.load.visible {
            self.single_mode = true;
            self.selected = None;
            self.dirty = true;
            return;
        }

        if self.load.visible {
            if let Some(i) = self.selected {
                let count = self.load.count();
                self.load.activate(i);
                self.dirty = true;
                if count != self.load.count() || !self.load.visible {
                    self.selected = None;
                }
            }
            return;
        }
        if self.selected == Some(4) && !self.profile.visible {
            let name = self.profile.store.current_code_page();
            self.load.select_profile(name.as_deref());
            self.load.open();
            self.selected = None;
            self.dirty = true;
            return;
        }
        if self.profile.visible {
            if let Some(i) = self.selected.or(self.profile.name.as_ref().map(|_| 0)) {
                let modal_before = self.profile.modal_open();
                self.profile.activate(i);
                self.dirty = true;
                if !self.profile.visible
                    || modal_before != self.profile.modal_open()
                    || self.profile.prompt_pending()
                {
                    self.selected = None;
                }
            }
            return;
        }
        if self.selected == Some(0) {
            self.profile.open_selection();
            self.selected = None;
            self.dirty = true;
            return;
        }
        if self.selected == Some(3) {
            self.open_multiplayer();
            self.selected = None;
            self.dirty = true;
            return;
        }
        if self.selected == Some(5) {
            self.settings.open();
            self.selected = None;
            self.pressed = false;
            self.pressed_origin = None;
            self.dirty = true;
            return;
        }
        if self.selected == Some(6) {
            self.desktop_quit.open(self.pointer_position);
            self.pressed = false;
            self.pressed_origin = None;
            self.light_click_target = HeldClick::default();
            self.dirty = true;
            return;
        }
        if let Some(i) = self.selected {
            self.pending = Some(i);
            self.dirty = true;
        }
    }
    pub fn is_editing(&self) -> bool {
        (self.multiplayer.visible && self.multiplayer.is_editing())
            || self.skirmish.is_editing()
            || (self.profile.visible && self.profile.name.is_some())
    }
    /// A key press on a frontend screen (UI mode 4). Only a focused text
    /// field reads keys; Tab, the arrows, Escape and every other key do
    /// nothing, and Return or Space never press a button. Repeats edit text
    /// only, without committing the field.
    pub fn key(&mut self, key: &Key, control: bool, repeat: bool) {
        match field_key_event(key, control, repeat, self.is_editing()) {
            Some(FieldKey::Erase) => self.erase(),
            Some(FieldKey::Commit) => self.commit_text(),
            Some(FieldKey::Text(text)) => self.input(text),
            None => (),
        }
    }
    /// Return on a focused text field. The common editor commits it and
    /// tells the owner (event 22, 443aa0); new-player registration treats
    /// that as its OK (495ed0). Return does nothing without a focused field.
    pub fn commit_text(&mut self) {
        if self.desktop_input_blocked() || !self.is_editing() {
            return;
        }
        if self.multiplayer.visible {
            self.multiplayer.commit_text();
        } else if self.skirmish.visible() {
            self.skirmish.commit_text();
        } else if self.profile.visible {
            let modal_before = self.profile.modal_open();
            self.profile.activate(0);
            if !self.profile.visible
                || modal_before != self.profile.modal_open()
                || self.profile.prompt_pending()
            {
                self.selected = None;
            }
            self.sync_main_panel();
        }
        self.dirty = true;
    }
    pub fn input(&mut self, text: &str) {
        if self.desktop_input_blocked() {
            return;
        }
        if self.multiplayer.visible {
            self.multiplayer.text(text);
            self.dirty = true;
            return;
        }
        if self.skirmish.visible() {
            self.skirmish.text(text);
            self.dirty = true;
            return;
        }
        if self.profile.visible {
            self.profile.input(text);
            self.dirty = true;
        }
    }
    pub fn erase(&mut self) {
        if self.desktop_input_blocked() {
            return;
        }
        if self.multiplayer.visible {
            self.multiplayer.erase();
            self.dirty = true;
            return;
        }
        if self.skirmish.visible() {
            self.skirmish.erase();
            self.dirty = true;
            return;
        }
        if self.profile.visible {
            self.profile.erase();
            self.dirty = true;
        }
    }
    pub fn scroll(&mut self, delta: i32) {
        if self.desktop_input_blocked() {
            return;
        }
        if self.multiplayer.visible {
            self.multiplayer.scroll(self.pointer_position, delta);
            self.dirty = true;
            return;
        }
        if self.skirmish.visible() {
            self.skirmish.scroll(self.pointer_position, delta);
            self.dirty = true;
            return;
        }
        if self.settings.page.is_some() {
            self.settings.scroll_boards(&self.assets.settings, delta);
            return;
        }
        if self.single.visible {
            self.single.scroll(delta);
            self.dirty = true;
            return;
        }
        if self.load.visible {
            self.load.scroll(delta);
            self.dirty = true;
        }
        if self.profile.visible {
            self.profile.scroll(delta);
            self.dirty = true;
        }
    }
    pub fn ui_tick(&self) -> u32 {
        self.ui_tick
    }
    pub fn observe_ui_tick(&mut self, counter: u32) {
        let changed = openmt2001::frontend_list::pulse_alpha(self.ui_tick)
            != openmt2001::frontend_list::pulse_alpha(counter);
        self.dirty |= changed
            && (self.single.hover_pulses(self.selected)
                || self.load.hover_pulses(self.selected)
                || self.profile.caret_pulses());
        self.ui_tick = counter;
        self.single.ui_tick = counter;
        self.load.ui_tick = counter;
        self.profile.ui_tick = counter;
        self.settings.observe_ui_tick(counter);
        self.skirmish.observe_ui_tick(counter);
        self.multiplayer.observe_ui_tick(counter);
    }
    pub fn invalidate(&mut self) {
        self.dirty = true;
    }
    pub fn draw(
        &mut self,
        renderer: &Renderer,
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
    ) -> Result<(), String> {
        if self.desktop_exit_requested {
            return Ok(());
        }
        self.resume_network_launch();
        self.multiplayer.poll();
        if self.multiplayer.visible {
            let panel = self.multiplayer.draw(
                renderer,
                self.pointer_position,
                self.pressed,
                self.modal_fade.alpha(),
            )?;
            renderer.draw_overlay(color, depth, &panel);
            if let Some((dialog, modal)) = self.multiplayer.join_presentation() {
                let prompt = self
                    .assets
                    .prompts
                    .prepare_frontend_dialog(renderer, dialog, modal)?;
                renderer.draw_overlay(color, depth, &prompt);
            }
            if let Some(message) = &self.multiplayer.notice {
                let modal = self
                    .assets
                    .prompts
                    .prepare_notice(renderer, 1600, message)?;
                renderer.draw_overlay(color, depth, &modal);
            }
            return Ok(());
        }
        if self.settings.page.is_some() {
            self.settings.update_levels(
                &self.assets.settings,
                renderer,
                self.pointer_position,
                self.settings_audio,
            )?;
            if let Some(panel) = &self.settings.prepared {
                renderer.draw_overlay(color, depth, panel);
            }
            return Ok(());
        }
        if self.skirmish.visible() {
            let panel = self.skirmish.draw(
                renderer,
                self.pointer_position,
                self.pressed,
                self.modal_fade.alpha(),
            )?;
            renderer.draw_overlay(color, depth, &panel);
            if let Some(message) = &self.skirmish.notice {
                let modal = self.assets.prompts.prepare_titled_notice(
                    renderer,
                    openmt2001::engine_wording::SKIRMISH_MAP_GONE_TITLE,
                    message,
                )?;
                renderer.draw_overlay(color, depth, &modal);
            }
            return Ok(());
        }
        if self.single.visible {
            if self.dirty {
                self.prepared = Some(self.single.draw(renderer, self.selected, self.pressed)?);
                self.dirty = false;
            }
            renderer.draw_overlay(color, depth, self.prepared.as_ref().unwrap());
            return Ok(());
        }
        if self.load.visible {
            if self.dirty {
                self.prepared = Some(self.load.draw(
                    renderer,
                    self.selected,
                    self.pressed,
                    self.pressed_origin,
                    self.modal_fade.alpha(),
                )?);
                self.dirty = false;
            }
            renderer.draw_overlay(color, depth, self.prepared.as_ref().unwrap());
            let pressed_button = (self.pressed
                && self.selected.is_some_and(|i| i < self.load.count()))
            .then_some(self.selected)
            .flatten();
            let cursor = self.pointer_position.unwrap_or([-1.; 2]);
            if let Some(dialog) = self.load.delete_prompt() {
                let panel = self.assets.prompts.prepare_screen_confirmation(
                    renderer,
                    dialog,
                    cursor,
                    pressed_button,
                )?;
                renderer.draw_overlay(color, depth, &panel);
            } else if let Some(request) = self.load.prompt_request() {
                let panel = self.assets.prompts.prepare_request(
                    renderer,
                    request,
                    cursor,
                    pressed_button,
                )?;
                renderer.draw_overlay(color, depth, &panel);
            }
            return Ok(());
        }
        if self.profile.visible {
            if self.dirty {
                self.prepared = Some(self.profile.draw(
                    renderer,
                    self.selected,
                    self.pressed,
                    self.modal_fade.alpha(),
                )?);
                self.dirty = false;
            }
            renderer.draw_overlay(color, depth, self.prepared.as_ref().unwrap());
            if let Some(dialog) = self.profile.generic_prompt() {
                let panel = self.assets.prompts.prepare_frontend_dialog(
                    renderer,
                    dialog,
                    self.profile.prompt_controls(),
                )?;
                renderer.draw_overlay(color, depth, &panel);
            }
            return Ok(());
        }
        if self.dirty {
            let mut buttons = Surface::solid();
            let main_colors = [
                [192, 0, 0],
                [192, 135, 0],
                [192, 192, 0],
                [0, 192, 0],
                [0, 0, 192],
                [110, 4, 171],
                [185, 7, 187],
            ];
            let mode_colors = [
                [192, 192, 0],
                [0, 192, 0],
                [0, 0, 192],
                [110, 4, 171],
                [185, 7, 187],
            ];
            let colors = if self.single_mode {
                &mode_colors[..]
            } else {
                &main_colors[..]
            };
            let bounds = if self.single_mode {
                &self.assets.bounds[1..6]
            } else {
                &self.assets.bounds[..]
            };
            for (i, &bounds) in bounds.iter().enumerate() {
                if self.single_mode && !self.mode_available(i) {
                    continue;
                }
                // Native4433fd..443444: event2/3 enter/leave sets flag335.
                // Event4 press sets330/334; event6 release clears them.
                for p in ui_button::background(
                    bounds,
                    colors[i],
                    main_button_state(self.pressed, self.pressed_origin, self.selected, i),
                )? {
                    match p {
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
                                buttons.line(a, z, color)
                            }
                        }
                        Primitive::Line { start, end, color } => buttons.line(start, end, color),
                    }
                }
            }
            for f in &mut self.assets.fonts {
                f.vertices.clear();
                f.alpha.clear();
            }
            let font = Font::parse(&self.assets.tab)?;
            let labels = if self.single_mode {
                &self.assets.mode_labels
            } else {
                &self.assets.labels
            };
            for (i, original_label) in labels.iter().enumerate() {
                if self.single_mode && !self.mode_available(i) {
                    continue;
                }
                let label = match self.profile.store.current {
                    Some(current) if !self.single_mode && i == 0 => {
                        name_row_label(&self.assets.language, &self.profile.store.names[current])
                    }
                    _ => original_label.clone(),
                };
                let label = &label;
                let [l, t, r, _] = bounds[i];
                let measure = font.layout(
                    label,
                    Layout {
                        origin: [0., 0.],
                        depth: 0.5,
                        scale: 1.,
                        gap: 0,
                        baseline: 0,
                    },
                )?;
                let width = measure
                    .iter()
                    .flat_map(|q| q.positions.iter().map(|p| p[0] + 0.5))
                    .fold(0.0f32, f32::max);
                let quads = font.layout(
                    label,
                    Layout {
                        origin: [(l + r - width) / 2., t + 5.],
                        depth: 0.5,
                        scale: 1.,
                        gap: 0,
                        baseline: 0,
                    },
                )?;
                for q in quads {
                    self.assets.fonts[q.page].quad(
                        q.positions.map(|p| [p[0], p[1]]),
                        q.uv,
                        [0xffffffff; 4],
                    );
                }
            }
            let mut modal = Surface::solid();
            let mut modal_fonts = self.assets.fonts.clone();
            for f in &mut modal_fonts {
                f.vertices.clear();
                f.alpha.clear();
            }
            if let Some(i) = self.pending {
                modal.rect([60., 195., 580., 285.], [0xee101030; 4]);
                let text = format!(
                    "{} - ESC RETURNS",
                    [
                        "NAME SCREEN PENDING",
                        "TUTORIALS PENDING",
                        "SINGLE PLAYER PENDING",
                        "MULTI-PLAYER PENDING",
                        "LOAD GAME PENDING",
                        "SETTINGS PENDING",
                    ][i]
                );
                let encoded: Vec<_> = text.bytes().map(|b| b - 32).collect();
                for q in font.layout(
                    &encoded,
                    Layout {
                        origin: [75., 222.],
                        depth: 0.5,
                        scale: 0.65,
                        gap: 0,
                        baseline: 0,
                    },
                )? {
                    modal_fonts[q.page].quad(
                        q.positions.map(|p| [p[0], p[1]]),
                        q.uv,
                        [0xffffffff; 4],
                    );
                }
            }
            let backdrop =
                modal_frame::Backdrop::new(&self.assets.base[..4], self.modal_fade.alpha());
            let mut draws = backdrop.draws();
            // 495730 paints these images after the bound model; they do not
            // inherit its descriptor alpha.
            draws.extend(
                self.assets
                    .base
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i >= 4 && (!self.single_mode || *i == 6))
                    .map(|(_, s)| s.draw()),
            );
            draws.push(buttons.draw());
            draws.extend(self.assets.fonts.iter().map(Surface::draw));
            if self.pending.is_some() {
                draws.push(modal.draw());
                draws.extend(modal_fonts.iter().map(Surface::draw));
            }
            let projection = [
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
            self.prepared = Some(renderer.prepare(&draws, projection, None)?);
            self.dirty = false;
        }
        renderer.draw_overlay(color, depth, self.prepared.as_ref().unwrap());
        if self.desktop_quit.active() {
            let panel = self
                .assets
                .prompts
                .prepare_desktop_quit(renderer, &self.desktop_quit)?;
            renderer.draw_overlay(color, depth, &panel);
        }
        Ok(())
    }
}

#[cfg(test)]
mod light_click_tests {
    use super::{
        HeldClick, MenuCuePage, generic_cue_target, held_entry_click, main_button_state,
        release_activates, release_activates_without_track,
    };

    #[test]
    fn picker_repeats_and_radios_cue_on_entry_without_release_activation() {
        use super::{PickerControl, PickerInput};
        let mut input = PickerInput::default();
        let arrow = Some(((6, 17), PickerControl::ScrollArrow(0)));
        let mut cue = HeldClick::default();
        assert!(input.sample(arrow, false));
        assert!(held_entry_click(
            &mut cue,
            arrow.map(|(key, _)| key),
            true,
            true
        ));
        for _ in 1..=10 {
            assert!(!input.sample(arrow, true));
            assert!(!held_entry_click(
                &mut cue,
                arrow.map(|(key, _)| key),
                true,
                true
            ));
        }
        assert!(input.sample(arrow, true));
        assert!(!input.sample(None, true));
        assert!(!held_entry_click(&mut cue, None, true, true));
        assert!(!input.sample(arrow, false));
        assert!(!held_entry_click(
            &mut cue,
            arrow.map(|(key, _)| key),
            true,
            true
        ));
        assert!(input.sample(arrow, true));
        input.cancel(); // release / focus loss adds nothing
        assert!(!input.sample(None, true));
        assert!(input.sample(arrow, false)); // next press resets delay
    }

    #[test]
    fn image_trigger_cues_rearm_after_a_real_leave_without_capturing() {
        let mut last = HeldClick::default();
        let target = Some((7, 2));
        assert!(held_entry_click(&mut last, target, true, false));
        assert!(!held_entry_click(&mut last, target, true, false));
        assert!(!held_entry_click(&mut last, None, true, false));
        assert!(held_entry_click(&mut last, target, true, false));
        assert!(!held_entry_click(&mut last, None, false, false));
    }

    #[test]
    fn generic_button_captures_first_held_entry_until_release() {
        let button = generic_cue_target(MenuCuePage::Main, Some(4), true, false, false);
        let mut last = HeldClick::default();
        assert!(held_entry_click(&mut last, button, true, true));
        assert!(!held_entry_click(&mut last, button, true, true));
        assert!(!held_entry_click(&mut last, None, true, true)); // leave while held
        assert!(!held_entry_click(&mut last, button, true, true));
        assert!(!held_entry_click(&mut last, None, false, true)); // release
        assert!(held_entry_click(&mut last, button, true, true)); // next press
    }

    #[test]
    fn single_menu_and_registration_buttons_cue_without_release_activation() {
        for (page, count) in [(MenuCuePage::SingleMenu, 5), (MenuCuePage::ProfileModal, 2)] {
            for i in 0..count {
                let mut last = HeldClick::default();
                let target = generic_cue_target(page, Some(i), true, false, true);
                assert!(held_entry_click(&mut last, target, true, true));
                assert!(!held_entry_click(&mut last, target, true, true));
                assert!(!held_entry_click(&mut last, None, true, true));
                assert!(!held_entry_click(&mut last, target, true, true));
                assert!(!release_activates(true, Some(i), None));
                assert!(!held_entry_click(&mut last, None, true, true));
            }
        }
        assert_eq!(
            generic_cue_target(MenuCuePage::ProfileModal, Some(0), true, false, false),
            None
        );
        assert_eq!(
            generic_cue_target(MenuCuePage::ProfileModal, Some(1), true, false, false),
            None
        );
    }

    #[test]
    fn only_generic_menu_buttons_cue() {
        let target =
            |page, selected, enabled| generic_cue_target(page, selected, true, false, enabled);
        assert_eq!(target(MenuCuePage::Main, Some(6), false), Some((0, 6)));
        assert_eq!(target(MenuCuePage::Load, Some(0), true), Some((1, 0)));
        assert_eq!(target(MenuCuePage::Load, Some(1), true), Some((1, 1)));
        assert_eq!(target(MenuCuePage::Load, Some(0), false), None);
        assert_eq!(target(MenuCuePage::Load, Some(2), false), None); // original import cannot delete
        assert_eq!(target(MenuCuePage::Load, Some(3), false), None); // list/slider
        assert_eq!(
            target(MenuCuePage::LoadPrompt, Some(1), false),
            Some((2, 1))
        );
        assert_eq!(target(MenuCuePage::Profile, Some(0), true), Some((3, 0)));
        assert_eq!(target(MenuCuePage::Profile, Some(2), false), None);
        assert_eq!(target(MenuCuePage::Profile, Some(4), true), None); // list row
        assert_eq!(target(MenuCuePage::Single, Some(0), true), Some((4, 0)));
        assert_eq!(target(MenuCuePage::Single, Some(1), true), Some((4, 1)));
        assert_eq!(target(MenuCuePage::Single, Some(3), true), Some((4, 3))); // Character arrow
        assert_eq!(target(MenuCuePage::Single, Some(0), false), None); // loading
        assert_eq!(target(MenuCuePage::Single, Some(4), true), None); // radio/list
        assert_eq!(
            generic_cue_target(MenuCuePage::Main, Some(0), false, false, false),
            None
        );
        assert_eq!(
            generic_cue_target(MenuCuePage::Main, Some(0), true, true, false),
            None
        );
    }

    #[test]
    fn drag_to_another_main_button_hover_cues_without_press_or_activation() {
        let a = main_button_state(true, Some(0), Some(0), 0);
        assert!(a.flag_330 && a.flag_334 && a.flag_335);
        let b = main_button_state(true, Some(0), Some(1), 1);
        assert!(b.flag_330 && b.flag_335);
        assert!(!b.flag_334);
        assert!(!release_activates(true, Some(0), Some(1)));
        assert!(release_activates(true, Some(0), Some(0)));
    }

    #[test]
    fn profile_track_release_keeps_the_last_held_drag_sample() {
        assert!(!release_activates_without_track(
            true,
            Some(12),
            Some(12),
            true
        ));
        assert!(release_activates_without_track(
            true,
            Some(11),
            Some(11),
            false
        ));
        assert!(!release_activates_without_track(true, Some(12), None, true));
    }
}

#[cfg(test)]
mod settings_route_tests {
    #[test]
    #[ignore = "requires original menu assets and scripts"]
    fn original_load_hold_uses_the_menu_pointer_and_timer_routes() {
        use super::*;
        let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
        let directory = read("ARCHIVE_DIR");
        let archive = read("ARCHIVE_BIN");
        let executable = read("EXE");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let parameter = openmt2001::fixtures::path("PARAMETERS");
        let installer = parameter.parent().unwrap().parent().unwrap();
        let exe = openmt2001::fixtures::path("EXE");
        let language = exe
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("US/language/usa");
        let scripts = openmt2001::fixtures::path("SCRIPTS");
        let scratch = openmt2001::fixtures::ScratchDirectory::new("LOAD_HOLD_ROUTE");
        let root = &scratch.0;
        let mut menu = Menu::new(
            Assets::load(
                &index,
                &archive,
                installer,
                &language,
                &scripts,
                root.clone(),
                root.join("imports"),
                &executable,
            )
            .unwrap(),
        );
        menu.profile.store.names = vec!["Hold Player".into()];
        menu.profile.store.current = Some(0);
        menu.profile.visible = false;
        let profile = crate::save_menu::selected_profile_root(root, "Hold Player".as_bytes());
        let bytes = [0x2000u32, 16, 300001, 12, 100, 3, u32::MAX, 0]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>();
        for name in ["A", "B"] {
            crate::save_menu::write_target(
                &profile,
                &crate::save_menu::Target::NewName(name.into()),
                &bytes,
            )
            .unwrap();
        }
        menu.selected = Some(4);
        menu.activate();
        assert!(menu.load.visible);
        let point = |row: usize| {
            (0..480)
                .map(|y| [50., y as f32])
                .find(|&point| menu.load.hit(point) == Some(3 + row))
                .unwrap()
        };
        let (a, b) = (point(0), point(1));
        let selected_path = |menu: &mut Menu| {
            menu.load.activate(0);
            menu.load.busy = false;
            menu.load.request.take()
        };
        menu.pointer(a);
        menu.mouse_button(true);
        assert!(
            !menu.load.generic_button_enabled(0),
            "press waits for held service"
        );
        menu.desktop_ui_event1(desktop_quit::Sample::default(), true);
        assert_eq!(selected_path(&mut menu), Some(profile.join("saves/A.sav")));
        assert!(!menu.light_click_on_held_entry());
        menu.pointer(b);
        assert_eq!(selected_path(&mut menu), Some(profile.join("saves/A.sav")));
        menu.desktop_ui_event1(desktop_quit::Sample::default(), true);
        assert_eq!(selected_path(&mut menu), Some(profile.join("saves/B.sav")));
        assert!(!menu.light_click_on_held_entry());
        menu.pointer([-50., -50.]);
        menu.mouse_button(false);
        assert_eq!(selected_path(&mut menu), Some(profile.join("saves/B.sav")));
        menu.pointer(a);
        menu.desktop_ui_event1(desktop_quit::Sample::default(), true);
        assert_eq!(selected_path(&mut menu), Some(profile.join("saves/B.sav")));
        menu.mouse_button(true);
        menu.mouse_button(false);
        assert_eq!(
            selected_path(&mut menu),
            Some(profile.join("saves/B.sav")),
            "a click shorter than a held service leaves selection alone"
        );
    }
    #[test]
    #[ignore = "requires original menu/settings assets; OPENMT2001_SCRIPTS points to scripts root"]
    fn main_menu_settings_route_persists_selected_profile_for_launch() {
        use super::*;
        use crate::profile_settings::Snapshot;
        use crate::settings_menu::{Button, Page};
        let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let executable = read("OPENMT2001_EXE");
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
        let scripts = openmt2001::fixtures::path("SCRIPTS");
        let scratch_root = openmt2001::fixtures::ScratchDirectory::new("SETTINGS_ROUTE");
        let root = scratch_root.0.clone();
        fs::create_dir_all(&root).unwrap();
        let assets = Assets::load(
            &index,
            &archive,
            installer,
            &language,
            &scripts,
            root.clone(),
            root.join("saves"),
            &executable,
        )
        .unwrap();
        let mut menu = Menu::new(assets);
        menu.profile.store.names = vec!["Settings Player".into(), "Other Player".into()];
        menu.profile.store.current = Some(0);
        menu.profile.visible = false;
        let path = menu.current_settings_path().unwrap();
        let initial = Snapshot::load(&path).unwrap();
        menu.settings_audio = initial.audio;
        menu.settings.graphics = initial.graphics;
        menu.settings.gameplay = initial.gameplay;
        menu.selected = Some(5);
        menu.activate(); // shared mouse-release / Enter activation path
        assert_eq!(menu.settings.page, Some(Page::Main));
        assert_eq!(menu.pending, None);
        assert!(
            !menu.enabled_cursor_hover(),
            "keyboard route alone is not pointer hover"
        );
        let [l, t, r, b] = menu
            .assets
            .settings
            .bounds(Page::Main, Button::Sound)
            .unwrap();
        menu.pointer([(l + r) * 0.5, (t + b) * 0.5]);
        assert!(menu.enabled_cursor_hover());
        menu.desktop_right_button(true);
        assert!(
            !menu.enabled_cursor_hover(),
            "physical Right suppresses action cursor"
        );
        menu.desktop_right_button(false);
        assert!(menu.enabled_cursor_hover());
        menu.pending = Some(2);
        assert!(
            !menu.enabled_cursor_hover(),
            "foreground overlay wins over Settings"
        );
        menu.pending = None;
        menu.pointer([1., 1.]);
        menu.selected = Some(5);
        assert!(
            !menu.enabled_cursor_hover(),
            "keyboard selection cannot replace pointer hit"
        );
        let click = |menu: &mut Menu, button| {
            let bounds = menu
                .assets
                .settings
                .bounds(menu.settings.page.unwrap(), button)
                .unwrap();
            menu.pointer([(bounds[0] + bounds[2]) / 2., (bounds[1] + bounds[3]) / 2.]);
            menu.mouse_button(true);
            menu.mouse_button(false);
        };
        click(&mut menu, Button::Gameplay);
        let track = menu
            .assets
            .settings
            .bounds(Page::Gameplay, Button::SensitivityTrack)
            .unwrap();
        menu.pointer([track[0], (track[1] + track[3]) / 2.]);
        menu.mouse_button(true);
        let held = menu.settings.gameplay;
        menu.cancel_input(); // focus loss must cancel without activating a button
        menu.pointer([track[2], (track[1] + track[3]) / 2.]);
        assert_eq!(
            menu.settings.gameplay, held,
            "unheld motion after focus loss dragged slider"
        );
        assert_eq!(menu.settings.page, Some(Page::Gameplay));
        click(&mut menu, Button::AutoRotate);
        click(&mut menu, Button::Back); // Gameplay -> Options
        assert_eq!(menu.settings.page, Some(Page::Main));
        click(&mut menu, Button::Back);
        assert_eq!(menu.settings.page, None);
        assert_eq!(menu.current_settings_path(), Some(path.clone()));
        assert_eq!(menu.profile.store.current, Some(0));
        assert!(menu.single.request.is_none());
        let launch = menu.settings_snapshot(); // same snapshot copied to Intro's launch levels
        launch.save(&path).unwrap();
        assert_eq!(Snapshot::load(&path).unwrap(), launch);
        assert_eq!(launch.gameplay.auto_rotate, !initial.gameplay.auto_rotate);
        assert_eq!(
            Snapshot::load(&crate::profile_settings::profile_path(
                &root,
                b"Other Player"
            ))
            .unwrap(),
            Snapshot::default()
        );
        menu.selected = Some(5);
        menu.activate();
        click(&mut menu, Button::Board);
        menu.scroll(100);
        let german = crate::board_selection::Name::parse(b"ger").unwrap();
        menu.pointer(menu.assets.settings.board_point_for_test(german).unwrap());
        menu.mouse_button(true);
        menu.mouse_button(false);
        click(&mut menu, Button::Back);
        assert_eq!(menu.settings.board, german);
        let chosen = menu.settings.board_language(installer).unwrap();
        let board = openmt2001::board::Board::from_v14(
            &openmt2001::pe::PeImage::parse(&executable).unwrap(),
        )
        .unwrap();
        menu.apply_board(&chosen, &board.blocks).unwrap();
        for id in 2242..menu.assets.language.len() {
            assert_eq!(
                menu.assets.language[id],
                chosen.row((id - 2241) as u32).unwrap()
            );
        }
        menu.settings.persist_board(&path).unwrap();
        assert_eq!(crate::board_selection::Name::load(&path).unwrap(), german);
        click(&mut menu, Button::Back); // Options -> main menu
        assert_eq!(menu.settings.page, None);
        assert_eq!(menu.pending, None);
    }
}

#[cfg(test)]
mod name_row_tests {
    use super::name_row_label;
    use openmt2001::level_text::ascii;

    /// A language table whose row 0 maps every byte to its own glyph, with
    /// the NAME row (1604) set to `format`.
    fn strings(format: &str) -> Vec<Vec<u8>> {
        let mut strings = vec![Vec::new(); 1605];
        strings[0] = (0..=223).collect();
        strings[1597] = ascii("NAME:");
        strings[1604] = ascii(format);
        strings
    }

    #[test]
    fn name_row_formats_language_row_1604_with_the_profile_name() {
        assert_eq!(
            name_row_label(&strings("NAME: %s"), "Setkon"),
            ascii("NAME: Setkon")
        );
        // Another language's row decides the wording and the name's place,
        // rather than 1597 plus a space.
        assert_eq!(
            name_row_label(&strings("%s, SPIELER"), "Setkon"),
            ascii("Setkon, SPIELER")
        );
    }
}

#[cfg(test)]
mod desktop_quit_route_tests {
    use super::*;
    #[test]
    #[ignore = "requires supplied menu assets/scripts and OPENMT2001_QUIT_TEST_ROOT disk scratch parent"]
    fn original_quit_no_reopen_yes_preserves_menu_and_blocks_background() {
        let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let executable = read("OPENMT2001_EXE");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let parameter = openmt2001::fixtures::path("PARAMETERS");
        let installer = parameter.parent().unwrap().parent().unwrap();
        let exe = openmt2001::fixtures::path("EXE");
        let language = exe
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("US/language/usa");
        let scripts = openmt2001::fixtures::path("SCRIPTS");
        let scratch_root = openmt2001::fixtures::ScratchDirectory::new("QUIT_TEST_ROOT");
        let root = scratch_root.0.clone();
        let mut menu = Menu::new(
            Assets::load(
                &index,
                &archive,
                installer,
                &language,
                &scripts,
                root.clone(),
                root.join("saves"),
                &executable,
            )
            .unwrap(),
        );
        menu.profile.store.names = vec!["Quit Player".into(), "Other Player".into()];
        menu.profile.store.current = Some(0);
        menu.profile.visible = false;
        fs::create_dir_all(root.join("saves")).unwrap();
        fs::write(root.join("saves/keep.sav"), b"untouched save sentinel").unwrap();
        fs::write(root.join("keep.profile"), b"untouched profile sentinel").unwrap();
        let snapshot = menu.settings_snapshot();
        let names = menu.profile.store.names.clone();
        let settings_path = menu.current_settings_path();
        menu.selected = Some(6);
        menu.activate();
        assert!(menu.desktop_quit_active());
        assert_eq!(menu.pending, None);
        let row0 = menu.assets.bounds[0];
        let background = [(row0[0] + row0[2]) * 0.5, (row0[1] + row0[3]) * 0.5];
        menu.pointer(background);
        assert!(!menu.enabled_cursor_hover()); // modal wins over actual menu row
        menu.mouse_button(true);
        menu.mouse_button(false);
        menu.erase();
        menu.input("changed");
        menu.activate();
        assert!(menu.desktop_quit_active());
        assert_eq!(menu.selected, Some(6));
        assert!(!menu.profile.visible && !menu.single.visible && !menu.load.visible);
        assert_eq!(menu.settings.page, None);
        let buttons = menu.assets.prompts.dialog_buttons(2);
        let point = |i: usize| {
            let b = buttons[i];
            [(b[0] + b[2]) * 0.5 - 40., (b[1] + b[3]) * 0.5]
        };
        menu.pointer(point(1));
        assert!(menu.enabled_cursor_hover());
        menu.mouse_button(true);
        assert!(menu.light_click_on_held_entry());
        assert!(!menu.light_click_on_held_entry()); // same held entry cues once
        menu.mouse_button(false); // No
        assert!(!menu.desktop_quit_active());
        assert!(!menu.take_desktop_exit());
        assert_eq!(menu.selected, Some(6));
        assert_eq!(menu.profile.store.names, names);
        assert_eq!(menu.profile.store.current, Some(0));
        assert_eq!(menu.settings_snapshot(), snapshot);
        assert_eq!(menu.current_settings_path(), settings_path);
        menu.activate(); // same retained Menu, fresh modal
        menu.pointer(point(0));
        menu.mouse_button(false); // old release cannot confirm
        assert!(menu.desktop_quit_active());
        menu.mouse_button(true);
        menu.mouse_button(false);
        assert!(!menu.desktop_quit_active());
        assert!(menu.take_desktop_exit());
        assert!(!menu.take_desktop_exit());
        assert_eq!(menu.profile.store.names, names);
        assert_eq!(
            fs::read(root.join("saves/keep.sav")).unwrap(),
            b"untouched save sentinel"
        );
        assert_eq!(
            fs::read(root.join("keep.profile")).unwrap(),
            b"untouched profile sentinel"
        );
    }
}

#[cfg(test)]
mod frontend_key_tests {
    use super::*;
    use crate::settings_menu::Page;

    fn character(text: &str) -> Key {
        Key::Character(text.into())
    }

    #[test]
    fn only_field_editing_keys_reach_a_frontend_screen() {
        for key in [
            NamedKey::Tab,
            NamedKey::ArrowUp,
            NamedKey::ArrowDown,
            NamedKey::ArrowLeft,
            NamedKey::ArrowRight,
            NamedKey::Escape,
            NamedKey::Delete,
            NamedKey::Home,
        ] {
            assert_eq!(field_key(&Key::Named(key), false), None, "{key:?}");
        }
        for text in ["a", "v", "A", "V", "c"] {
            assert_eq!(field_key(&character(text), true), None, "Ctrl+{text}");
        }
        assert_eq!(field_key(&Key::Named(NamedKey::Space), true), None);
        assert_eq!(
            field_key(&Key::Named(NamedKey::Backspace), false),
            Some(FieldKey::Erase)
        );
        assert_eq!(
            field_key(&Key::Named(NamedKey::Enter), false),
            Some(FieldKey::Commit)
        );
        assert_eq!(
            field_key(&Key::Named(NamedKey::Space), false),
            Some(FieldKey::Text(" "))
        );
        assert_eq!(field_key(&character("b"), false), Some(FieldKey::Text("b")));
    }

    #[test]
    fn repeated_field_keys_type_and_erase_with_existing_limits() {
        use crate::ui::text_field::{FieldFont, Rule};
        // One synthetic glyph advances seven pixels; every input maps to it.
        let mut tab = [0; 48];
        tab[..4].copy_from_slice(&1u32.to_le_bytes());
        tab[36..40].copy_from_slice(&8i32.to_le_bytes());
        tab[40..44].copy_from_slice(&11i32.to_le_bytes());
        let font = FieldFont {
            tab: &tab,
            map: &[],
        };
        for rule in [
            Rule {
                max_bytes: Some(3),
                width: None,
                filename_safe: false,
            },
            Rule {
                max_bytes: None,
                width: Some(21),
                filename_safe: false,
            },
        ] {
            let mut text = String::new();
            let mut route = |key: &Key, repeat| {
                match field_key_event(key, false, repeat, true) {
                    Some(FieldKey::Text(typed)) => {
                        rule.type_text(&mut text, typed, font);
                    }
                    Some(FieldKey::Erase) => {
                        text.pop();
                    }
                    Some(FieldKey::Commit) => panic!("unexpected commit"),
                    None => (),
                }
                text.clone()
            };
            assert_eq!(route(&character("a"), false), "a");
            assert_eq!(route(&character("a"), true), "aa");
            assert_eq!(route(&character("a"), true), "aaa");
            assert_eq!(route(&character("a"), true), "aaa");
            assert_eq!(route(&Key::Named(NamedKey::Enter), true), "aaa");
            for expected in ["aa", "a", "", ""] {
                assert_eq!(route(&Key::Named(NamedKey::Backspace), true), expected);
            }
        }
    }

    #[test]
    fn repeats_do_not_reach_unfocused_fields_or_trigger_other_actions() {
        for editing in [false, true] {
            for key in [
                NamedKey::Enter,
                NamedKey::Escape,
                NamedKey::Tab,
                NamedKey::ArrowDown,
            ] {
                assert_eq!(
                    field_key_event(&Key::Named(key), false, true, editing),
                    None
                );
            }
            assert_eq!(field_key_event(&character("a"), true, true, editing), None);
        }
        for key in [
            character("a"),
            Key::Named(NamedKey::Space),
            Key::Named(NamedKey::Backspace),
        ] {
            assert_eq!(field_key_event(&key, false, true, false), None);
        }
        assert_eq!(
            field_key_event(&Key::Named(NamedKey::Space), false, true, true),
            Some(FieldKey::Text(" "))
        );
        assert_eq!(
            field_key_event(&Key::Named(NamedKey::Enter), false, false, true),
            Some(FieldKey::Commit)
        );
    }

    /// Everything a stray key could change on the frontend.
    fn screen(menu: &Menu) -> impl PartialEq + std::fmt::Debug + use<> {
        (
            (menu.selected, menu.pending, menu.main_panel_shown()),
            (
                menu.profile.visible,
                menu.profile.name.clone(),
                menu.profile.store.names.clone(),
                menu.profile.store.current,
            ),
            (menu.settings.page, menu.single.visible, menu.single_mode),
            (
                menu.load.visible,
                menu.multiplayer.visible,
                menu.skirmish.visible(),
                menu.desktop_quit_active(),
            ),
        )
    }

    #[test]
    fn a_finished_network_game_returns_to_the_session_list() {
        let scratch = tempfile::tempdir().unwrap();
        let mut menu = Menu::routing_test_fixture(scratch.path());
        assert!(!menu.multiplayer.visible);
        menu.finish_result(crate::live_host::ResultMenu::Sessions)
            .unwrap();
        // The same screen the Multi-Player button opens; nothing else is up.
        assert!(menu.multiplayer.visible);
        assert!(!menu.load.visible && !menu.single.visible && !menu.skirmish.visible());
        // The main menu target leaves the session list closed.
        let mut menu = Menu::routing_test_fixture(scratch.path());
        menu.finish_result(crate::live_host::ResultMenu::Main)
            .unwrap();
        assert!(!menu.multiplayer.visible);
    }

    fn press_stray_keys(menu: &mut Menu, editing: bool) {
        let mut keys = vec![
            (Key::Named(NamedKey::Tab), false),
            (Key::Named(NamedKey::ArrowDown), false),
            (Key::Named(NamedKey::ArrowUp), false),
            (Key::Named(NamedKey::Escape), false),
            (character("a"), true),
            (character("v"), true),
        ];
        if !editing {
            keys.extend([
                (Key::Named(NamedKey::Enter), false),
                (Key::Named(NamedKey::Space), false),
            ]);
        }
        for (key, control) in keys {
            let before = screen(menu);
            menu.key(&key, control, false);
            assert_eq!(screen(menu), before, "{key:?} control={control}");
        }
    }

    #[test]
    #[ignore = "requires supplied menu assets/scripts"]
    fn frontend_screens_ignore_navigation_escape_and_clipboard_keys() {
        let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
        let directory = read("ARCHIVE_DIR");
        let archive = read("ARCHIVE_BIN");
        let executable = read("EXE");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let parameter = openmt2001::fixtures::path("PARAMETERS");
        let exe = openmt2001::fixtures::path("EXE");
        let scratch_root = openmt2001::fixtures::ScratchDirectory::new("TEST_SCRATCH");
        let root = scratch_root.0.clone();
        fs::create_dir_all(&root).unwrap();
        let mut menu = Menu::new(
            Assets::load(
                &index,
                &archive,
                parameter.parent().unwrap().parent().unwrap(),
                &exe.parent()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .join("US/language/usa"),
                &openmt2001::fixtures::path("SCRIPTS"),
                root.clone(),
                root.join("saves"),
                &executable,
            )
            .unwrap(),
        );
        menu.participant_test_named_profile("Key Player");

        // Main menu, with and without a hovered entry.
        assert!(menu.main_panel_shown());
        press_stray_keys(&mut menu, false);
        menu.select(Some(2), false);
        press_stray_keys(&mut menu, false);
        menu.select(None, false);

        // Options and one of its pages.
        menu.select(Some(5), false);
        menu.activate();
        assert_eq!(menu.settings.page, Some(Page::Main));
        press_stray_keys(&mut menu, false);
        menu.settings.page = Some(Page::Sound);
        press_stray_keys(&mut menu, false);
        menu.settings.page = None;

        // Player Selection.
        menu.select(Some(0), false);
        menu.activate();
        assert!(menu.profile.visible && menu.profile.name.is_none());
        press_stray_keys(&mut menu, false);

        // New Player: the focused field takes text, Backspace and Return only.
        menu.select(Some(0), false);
        menu.activate();
        assert_eq!(menu.profile.name.as_deref(), Some(""));
        for text in ["B", "o", "b", "s"] {
            menu.key(&character(text), false, false);
        }
        press_stray_keys(&mut menu, true);
        assert_eq!(menu.profile.name.as_deref(), Some("Bobs"));
        menu.key(&Key::Named(NamedKey::Backspace), false, false);
        assert_eq!(menu.profile.name.as_deref(), Some("Bob"));
        menu.key(&character("s"), false, true);
        menu.key(&character("s"), false, true);
        assert_eq!(menu.profile.name.as_deref(), Some("Bobss"));
        menu.key(&Key::Named(NamedKey::Backspace), false, true);
        menu.key(&Key::Named(NamedKey::Backspace), false, true);
        assert_eq!(menu.profile.name.as_deref(), Some("Bob"));
        menu.key(&Key::Named(NamedKey::Enter), false, true);
        assert_eq!(menu.profile.name.as_deref(), Some("Bob"));
        menu.key(&Key::Named(NamedKey::Space), false, false);
        menu.key(&character("Z"), false, false);
        menu.key(&Key::Named(NamedKey::Enter), false, false);
        assert!(menu.profile.visible && menu.profile.name.is_none());
        assert_eq!(menu.profile.store.names, ["Key Player", "Bob Z"]);
        assert_eq!(menu.profile.store.current, Some(1));
    }
}

fn mode_available(catalog: &openmt2001::level_catalog::Catalog, index: usize) -> bool {
    match index {
        // 0x499160 always opens Campaign; its picker owns the empty state.
        0 => true,
        1 => catalog
            .levels
            .iter()
            .any(|l| (300000..=300006).contains(&l.id())),
        2 => catalog.find(400002).is_some(),
        // Custom has its own empty-state browser; Back is always present.
        _ => true,
    }
}

#[cfg(test)]
mod older_content_tests {
    #[test]
    fn absent_modes_have_no_menu_action() {
        let catalog = openmt2001::level_catalog::Catalog::default();
        for mode in 1..3 {
            assert!(!super::mode_available(&catalog, mode));
        }
        assert!(super::mode_available(&catalog, 0));
        assert!(super::mode_available(&catalog, 4));
    }
}

#[cfg(test)]
impl Menu {
    #[cfg(test)]
    pub(crate) fn panel_admission_test_fixture(root: &std::path::Path) -> Self {
        let mut menu = Self::routing_test_fixture(root);
        menu.assets.locator = crate::locator::Assets::toolbar_admission_test_fixture();
        menu
    }
    /// Invented auction strip and left-panel header geometry for hover tests.
    pub(crate) fn hud_hover_test_fixture(root: &std::path::Path, header: [f32; 4]) -> Self {
        let mut menu = Self::routing_test_fixture(root);
        menu.assets.auction_notice = crate::auction_notice::Assets::hover_test_fixture();
        menu.assets.locator =
            crate::locator::Assets::routing_test_fixture().with_header_strip_test_bounds(header);
        menu
    }
    pub(crate) fn routing_test_fixture(root: &std::path::Path) -> Self {
        let mut strings = vec![vec![]; 2400];
        strings[0] = (0..95).collect();
        let assets = Assets {
            skirmish: Some(skirmish_route::Route::routing_test_fixture()),
            multiplayer: Some(multiplayer_route::Route::routing_test_fixture()),
            settings: crate::settings_menu::Assets::routing_test_fixture(),
            planning: crate::build_view::Assets::routing_test_fixture(),
            prompts: crate::prompt::Assets::synthetic_frontend(strings.clone()),
            portrait_prompts: crate::prompt::Assets::synthetic_frontend(strings.clone()),
            event_list: crate::event_list::Assets::routing_test_fixture(),
            stats: crate::stats_panel::Assets::input_test_assets(),
            market_share: crate::market_share_panel::Assets::routing_test_fixture(),
            cards: crate::card_panel::Assets::routing_test_fixture(),
            business: crate::business_view::Assets::routing_test_fixture(),
            auction_notice: crate::auction_notice::Assets::routing_test_fixture(),
            auction_panel: crate::auction_panel::Assets::routing_test_fixture(),
            notifications: crate::notice_panel::Assets::routing_test_fixture(),
            comparison: crate::comparison::Assets::routing_test_fixture(),
            locator: crate::locator::Assets::routing_test_fixture(),
            adjustment: crate::business_adjustment::Assets::routing_test_fixture(),
            profile: Some(crate::profile::Profile::routing_test_fixture(
                root,
                vec!["Trial".into(), "Spare".into()],
            )),
            scripts_root: Default::default(),
            original_profiles: Default::default(),
            catalog: Default::default(),
            profile_root: root.to_path_buf(),
            load: Some(crate::load::Load::routing_test_fixture()),
            single: Some(crate::singleplayer::SinglePlayer::routing_test_fixture()),
            base: Default::default(),
            fonts: Default::default(),
            tab: Default::default(),
            labels: vec![vec![]; 7],
            mode_labels: vec![vec![]; 5],
            language: strings,
            bounds: vec![[0.; 4]; 7],
        };
        Self::new(assets)
    }
}

#[cfg(test)]
#[path = "menu_held_routing_tests.rs"]
pub(crate) mod held_routing_tests;

#[cfg(test)]
#[path = "menu_held_family_tests.rs"]
mod held_family_tests;

#[cfg(test)]
#[path = "menu_catalog_tests.rs"]
mod catalog_tests;

#[cfg(test)]
mod engine_settings_offer_tests {
    use super::*;

    #[test]
    fn the_engine_settings_button_is_offered_on_the_main_page_and_options_only() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("menu-engine-offer");
        let mut menu = Menu::routing_test_fixture(&scratch.0);
        menu.profile.visible = false;
        menu.load.visible = false;
        menu.single.visible = false;
        menu.multiplayer.visible = false;
        assert!(menu.offers_engine_settings(), "main menu page");

        // Options screens, from the menu: the main page and every sub-page.
        menu.settings.open();
        for page in [
            crate::settings_menu::Page::Main,
            crate::settings_menu::Page::Sound,
            crate::settings_menu::Page::Graphics,
            crate::settings_menu::Page::Gameplay,
            crate::settings_menu::Page::Board,
        ] {
            menu.settings.page = Some(page);
            assert!(menu.offers_engine_settings(), "{page:?}");
        }
        // ...unless something is mid-activation.
        menu.pending = Some(0);
        assert!(!menu.offers_engine_settings());
        menu.pending = None;
        menu.settings.page = None;

        // Every other menu screen keeps its own layout.
        menu.profile.visible = true;
        assert!(!menu.offers_engine_settings(), "profile");
        menu.profile.visible = false;
        menu.load.visible = true;
        assert!(!menu.offers_engine_settings(), "load game");
        menu.load.visible = false;
        menu.single.visible = true;
        assert!(!menu.offers_engine_settings(), "single player");
        menu.single.visible = false;
        menu.multiplayer.visible = true;
        assert!(!menu.offers_engine_settings(), "multiplayer");
        menu.multiplayer.visible = false;
        menu.single_mode = true;
        assert!(!menu.offers_engine_settings(), "mode picker");
        menu.single_mode = false;
        menu.desktop_exit_requested = true;
        assert!(!menu.offers_engine_settings(), "quitting");
        menu.desktop_exit_requested = false;
        assert!(menu.offers_engine_settings());
    }
}
