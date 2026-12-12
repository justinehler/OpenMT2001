//! LAN and direct-IP lobby route. Connect/probe work lives in network::lobby::worker;
//! no blocking socket calls, DNS or worker joins occur in this UI adapter.
use super::skirmish_route::{decode, encode, objective};
use crate::{skirmish_roster as roster, skirmish_setup as setup};
use openmt2001::{
    executable::release::Release,
    game_data::interface::{MAP_TRANSFER_NOTICES, MapTransferNotices},
    level_catalog::{Catalog, Labels},
    network::{
        JoinRole, RowKind, discovery,
        lobby::{
            Action, Settings, Snapshot,
            worker::{Handle, MapStatus, Open, ReconnectCredentials, Selection, Update, View},
        },
        snapshot_transfer::RejectReason,
    },
    render::{PreparedScene, Renderer},
    skirmish::roster::{Kind, Participant},
};
use std::path::{Path, PathBuf};
#[path = "multiplayer_browser.rs"]
mod browser_panel;
use crate::multiplayer_launch::{DEFAULT_PORT, MAX_PASSWORD_LEN, Mode, Options};
use browser_panel::{BrowserPanel, Text};

/// Mask a password string into `*` bytes for UI display without exposing plaintext.
pub(crate) fn masked_password(password: &str) -> Vec<u8> {
    vec![b'*'; password.chars().count()]
}

fn direct_address(text: &str, port: u16) -> Result<std::net::SocketAddr, String> {
    text.parse()
        .or_else(|_| text.parse::<std::net::IpAddr>().map(|ip| (ip, port).into()))
        .map_err(|_| "Invalid direct-IP address".into())
}
fn host_address(port: u16) -> std::net::SocketAddr {
    (std::net::Ipv4Addr::UNSPECIFIED, port).into()
}
fn fail(error: impl std::fmt::Display) {
    eprintln!("Multiplayer: {error}");
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Browser,
    Setup,
    Waiting,
    Lobby,
}
/// The shared portrait-free prompt at 0x88c0d4 (0x4a63a0/0x4a62a0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JoinPrompt {
    Connecting,
    Failed,
}
impl JoinPrompt {
    fn dialog(self) -> crate::human_dialog::Dialog {
        crate::human_dialog::Dialog {
            portrait: crate::human_dialog::NO_PORTRAIT,
            title: 0x8bb,
            body: if self == Self::Connecting {
                0x8ba
            } else {
                0x8b9
            },
            buttons: [
                if self == Self::Connecting {
                    0x59c
                } else {
                    0x59d
                },
                0,
            ],
            button_count: 1,
            callback: 0x4a6260,
            timeout: false,
            ..Default::default()
        }
    }
}
struct Browser {
    address: String,
    password: String,
    results: Vec<Selection>,
    direct: Vec<[u8; 16]>,
    discovery: Option<discovery::Browser>,
    discovery_started: bool,
    selected: Option<usize>,
    scroll: browser_panel::Scroll,
    editing: bool,
    password_editing: bool,
    spectate_mode: bool,
    port: u16,
    join_only: bool,
    map_missing: bool,
}
impl Default for Browser {
    fn default() -> Self {
        Self {
            address: String::new(),
            password: String::new(),
            results: Vec::new(),
            direct: Vec::new(),
            discovery: None,
            discovery_started: false,
            selected: None,
            scroll: Default::default(),
            editing: false,
            password_editing: false,
            spectate_mode: false,
            port: DEFAULT_PORT,
            join_only: false,
            map_missing: false,
        }
    }
}
impl Browser {
    fn invalidate(&mut self) {
        self.results.clear();
        self.direct.clear();
        self.stop_discovery();
        self.selected = None;
        self.scroll = Default::default();
        self.map_missing = false;
    }
    fn stop_discovery(&mut self) {
        self.discovery = None;
        self.discovery_started = false;
    }
    fn discovered(&mut self, selections: Vec<Selection>) {
        let selected = self
            .selected
            .and_then(|i| self.results.get(i))
            .map(|r| r.session);
        self.results.retain(|r| {
            self.direct.contains(&r.session) || selections.iter().any(|s| s.session == r.session)
        });
        for selection in selections {
            if let Some(row) = self
                .results
                .iter_mut()
                .find(|r| r.session == selection.session)
            {
                row.snapshot = selection.snapshot;
            } else if self.results.len() < discovery::MAX_SESSIONS {
                self.results.push(selection);
            }
        }
        self.selected =
            selected.and_then(|session| self.results.iter().position(|r| r.session == session));
        if self.selected.is_none() {
            self.map_missing = false;
            self.scroll.description_first = 0;
        }
    }
    fn selection(&self) -> Option<&Selection> {
        self.selected.and_then(|i| self.results.get(i)).filter(|r| {
            direct_address(&self.address, self.port).ok() == Some(r.address)
                && (self.spectate_mode || r.snapshot.capacity().0 < r.snapshot.capacity().1)
        })
    }
    /// Target address for a read-only spectator join: either the selected
    /// session (even if all player slots are full) or a valid typed direct-IP.
    fn spectate_address(&self) -> Option<std::net::SocketAddr> {
        self.selected
            .and_then(|i| self.results.get(i))
            .map(|r| r.address)
            .or_else(|| direct_address(&self.address, self.port).ok())
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Browser(usize),
    BrowserRow(usize),
    BrowserScroll(browser_panel::ScrollAction),
    Setup(setup::Action),
    Lobby(usize),
    Chat,
    Name,
    JoinButton,
}
#[derive(Default)]
struct BrowserInput {
    down: bool,
    point: Option<[f32; 2]>,
    list_held: bool,
    track: Option<browser_panel::ScrollAction>,
    picker: crate::menu::PickerInput,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum LobbyFocus {
    None,
    Name,
    Chat,
}
pub struct Route {
    pub request: Option<crate::intro::connected_start::Request>,
    pub busy: bool,
    cancellation: Option<openmt2001::network::lobby::worker::Cancellation>,
    pub visible: bool,
    pub notice: Option<String>,
    /// Plain-words notices (title, text) the window shows over this screen in
    /// its notice modal, oldest first.
    pub(crate) notices: Vec<(&'static str, String)>,
    /// Notices about the player's files, for the window to show.
    pub(crate) user_notices: Vec<String>,
    /// The original release this player's own files are.
    release: Release,
    page: Page,
    browser: Browser,
    browser_input: BrowserInput,
    launch: Options,
    setup: Option<setup::State>,
    setup_input: setup::Input,
    setup_panel: setup::SetupPanel,
    roster_panel: roster::RosterPanel,
    worker: Option<Handle>,
    view: Option<View>,
    /// Resolve the selected script once on lobby admission, never while drawing.
    lobby_objective: Option<(u32, Result<i32, String>)>,
    catalog: Catalog,
    scripts: PathBuf,
    executable: Vec<u8>,
    /// The game's own map transfer lines, or the engine's for a copy without.
    map_notices: MapTransferNotices,
    strings: Vec<Vec<u8>>,
    map: Vec<u8>,
    token_names: [Vec<u8>; 10],
    name: Vec<u8>,
    save_root: PathBuf,
    token: i8,
    press: Option<Target>,
    browser_panel: BrowserPanel,
    /// The lobby's Chat Window input (0x4a0ff0).
    chat_input: Vec<u8>,
    /// Local name text, retained across blur and until its publication arrives.
    name_input: Option<Vec<u8>>,
    /// Whether `name_input` has been committed to the worker (as opposed to an
    /// unfocused local draft).
    name_submitted: bool,
    lobby_focus: LobbyFocus,
    /// The map popup a joining player sees at Start (0x49f1e0): downloading
    /// with Cancel, or the overwrite question with two answers.
    map_prompt: Option<MapStatus>,
    join_prompt: Option<JoinPrompt>,
    join_modal: crate::desktop_quit::Modal,
    join_button: [f32; 4],
    /// Last active multiplayer match credentials retained in memory after an
    /// unexpected disconnect so the player can reconnect without re-entering a lobby.
    reconnect_credentials: Option<ReconnectCredentials>,
}
/// The map popup title and buttons are language text IDs.
const MAP_POPUP_TITLE: usize = 0x8bb;
const MAP_CANCEL: usize = 0x59c;
const MAP_OVERWRITE_YES: usize = 0x664;
const MAP_OVERWRITE_NO: usize = 0x665;
/// A notice line as drawn, with line breaks as spaces.
fn notice_line(text: &[u8]) -> Vec<u8> {
    text.iter()
        .map(|&byte| if byte < 32 { b' ' } else { byte })
        .collect()
}
/// A session's list row: its name and the host's game version, in the
/// original's two-decimal format (1.3 shows as 1.30).
fn session_row(name: &[u8], release: Release) -> Vec<u8> {
    let [major, minor] = release.caption_numbers();
    let mut text = name.to_vec();
    text.extend_from_slice(format!(" (v{major}.{minor}0)").as_bytes());
    text
}
fn inside(b: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3]
}
fn type_chat_text(
    input: &mut Vec<u8>,
    text: &str,
    measure: impl FnMut(&[u8]) -> Result<i32, String>,
) {
    crate::chat_panel::append_text(input, text, 50, 250, measure);
}
impl Route {
    pub fn observe_ui_tick(&mut self, counter: u32) {
        self.setup_panel.ui_tick = counter;
        self.roster_panel.ui_tick = counter;
    }

    pub(crate) fn apply_board(
        &mut self,
        board: &openmt2001::packed_language::PackedLanguage,
        strings: &[Vec<u8>],
    ) -> Result<(), String> {
        crate::board_selection::overlay(&mut self.strings, board)?;
        self.setup_panel.apply_board_language(strings)?;
        self.roster_panel.apply_board(board)
    }

    #[allow(dead_code)]
    pub fn new(
        index: &openmt2001::archive::ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        scripts: &Path,
        strings: &[&[u8]],
        executable: &[u8],
    ) -> Result<Self, String> {
        let image = openmt2001::pe::PeImage::parse(executable)?;
        Self::new_with_image(
            index, archive, installer, scripts, strings, executable, &image,
        )
    }

    pub fn new_with_image(
        index: &openmt2001::archive::ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        scripts: &Path,
        strings: &[&[u8]],
        executable: &[u8],
        image: &openmt2001::pe::PeImage<'_>,
    ) -> Result<Self, String> {
        let map = strings.first().ok_or("Missing language mapping")?.to_vec();
        let roster_panel = roster::RosterPanel::new_with_image(
            index, archive, installer, strings, image, 0xbb000a28,
        )?;
        let token_names = roster_panel.token_names(|g| decode(&map, g))?;
        let mut setup_panel = setup::SetupPanel::new_with_image(
            index, archive, installer, strings, image, 0xbb000a28,
        )?;
        setup_panel.network_mode();
        let map_notices = image
            .game_data()?
            .get(MAP_TRANSFER_NOTICES)
            .cloned()
            .unwrap_or_else(|_| openmt2001::engine_wording::map_transfer_notices());
        Ok(Self {
            map_notices,
            request: None,
            busy: false,
            cancellation: None,
            visible: false,
            notice: None,
            notices: Vec::new(),
            user_notices: Vec::new(),
            release: image.release(),
            page: Page::Browser,
            browser: Browser::default(),
            browser_input: BrowserInput::default(),
            launch: Options::default(),
            setup: None,
            setup_input: setup::Input::default(),
            setup_panel,
            roster_panel,
            worker: None,
            view: None,
            lobby_objective: None,
            catalog: Catalog::default(),
            scripts: scripts.into(),
            executable: executable.to_vec(),
            strings: strings.iter().map(|s| s.to_vec()).collect(),
            map,
            token_names,
            name: vec![],
            save_root: PathBuf::new(),
            token: 0,
            press: None,
            browser_panel: BrowserPanel::new(index, archive, installer)?,
            chat_input: vec![],
            name_input: None,
            name_submitted: false,
            lobby_focus: LobbyFocus::Chat,
            map_prompt: None,
            join_prompt: None,
            join_modal: Default::default(),
            join_button: [0.; 4],
            reconnect_credentials: None,
        })
    }
    pub(crate) fn configure_launch(&mut self, options: Options) {
        self.browser.port = options.port;
        self.browser.spectate_mode = options.spectate;
        if let Some(password) = &options.password {
            self.browser.password = password.clone();
        }
        self.launch = options;
    }
    /// Retain or clear in-memory reconnect credentials after a live match ends.
    pub(crate) fn retain_reconnect(&mut self, credentials: Option<ReconnectCredentials>) {
        self.reconnect_credentials = credentials;
    }
    /// Currently retained in-memory reconnect credentials, if any.
    #[allow(dead_code)]
    pub(crate) fn reconnect_credentials(&self) -> Option<&ReconnectCredentials> {
        self.reconnect_credentials.as_ref()
    }
    pub fn open(&mut self, catalog: Catalog, name: &[u8], token: usize, save_root: PathBuf) {
        self.save_root = save_root;
        if let Some(cancellation) = self.cancellation.take() {
            cancellation.cancel();
        }
        self.worker = None;
        self.request = None;
        self.busy = false;
        self.view = None;
        self.lobby_objective = None;
        self.chat_input.clear();
        self.name_input = None;
        self.name_submitted = false;
        self.lobby_focus = LobbyFocus::Chat;
        self.catalog = catalog;
        self.name = name.to_vec();
        self.token = token as i8;
        self.visible = true;
        self.page = Page::Browser;
        self.notice = None;
        self.browser.invalidate();
        self.press = None;
        self.map_prompt = None;
        self.clear_join_prompt();
        self.browser.join_only = false;
        self.browser.editing = false;
        self.browser.password_editing = false;
        self.browser.spectate_mode = self.launch.spectate;
        if let Some(password) = &self.launch.password {
            self.browser.password = password.clone();
        }
        let result = match self.launch.mode.take() {
            Some(Mode::Host) => self.open_host_setup(),
            Some(Mode::Join(ip)) => {
                self.browser.join_only = true;
                let addr = std::net::SocketAddr::from((ip, self.browser.port));
                self.browser.address = addr.to_string();
                if self.launch.spectate {
                    self.spectate(addr, Handle::open_with_scripts);
                    Ok(())
                } else {
                    self.activate_inner(Some(Target::Browser(2)), None)
                }
            }
            None => Ok(()),
        };
        if let Err(error) = result {
            fail(error);
        }
    }
    pub(crate) fn configure_join_button(&mut self, bounds: [f32; 4]) {
        self.join_button = bounds;
    }
    pub(crate) fn join_presentation(
        &self,
    ) -> Option<(crate::human_dialog::Dialog, &crate::desktop_quit::Modal)> {
        self.join_modal.active().then_some(())?;
        Some((self.join_prompt?.dialog(), &self.join_modal))
    }
    pub(crate) fn join_right_button(&mut self, down: bool) {
        self.join_modal.right(down);
    }
    pub(crate) fn join_ui_event1(&mut self, sample: crate::desktop_quit::Sample) {
        for (button, edge) in self.join_modal.event1(sample).into_iter().enumerate() {
            if edge && self.join_modal.active() {
                if button == 0 || self.join_prompt == Some(JoinPrompt::Failed) {
                    self.back();
                } else {
                    // 0x4a6260 only cancels for reply zero. Backspace releases
                    // the progress modal while the asynchronous join continues.
                    self.join_modal.reply_with(button, |_, _| {});
                    self.page = Page::Browser;
                }
            }
        }
    }
    fn clear_join_prompt(&mut self) {
        let right = self.join_modal.blocked_by_right();
        self.join_prompt = None;
        self.join_modal = Default::default();
        self.join_modal.right(right);
        self.press = None;
    }
    fn join(
        &mut self,
        selection: Selection,
        open: impl FnOnce(Open, PathBuf) -> Result<Handle, String>,
    ) {
        self.page = Page::Waiting;
        self.join_prompt = Some(JoinPrompt::Connecting);
        self.join_modal.open(None);
        self.press = None;
        let role = if self.browser.spectate_mode {
            JoinRole::Spectator
        } else {
            JoinRole::Player
        };
        let open_req =
            Open::join_with_role(selection, self.name.clone(), self.token, self.release, role)
                .with_password(self.browser.password.as_bytes());
        let result = open(open_req, self.scripts.clone());
        match result {
            Ok(worker) => self.worker = Some(worker),
            Err(error) => self.apply_update(Update::Failed(error)),
        }
    }
    fn spectate(
        &mut self,
        address: std::net::SocketAddr,
        open: impl FnOnce(Open, PathBuf) -> Result<Handle, String>,
    ) {
        self.page = Page::Waiting;
        self.join_prompt = Some(JoinPrompt::Connecting);
        self.join_modal.open(None);
        self.press = None;
        self.browser.editing = false;
        self.browser.password_editing = false;
        let name = if self.name.is_empty() {
            b"Spectator".to_vec()
        } else {
            self.name.clone()
        };
        let open_req = Open::Spectate {
            address,
            name,
            release: self.release,
        }
        .with_password(self.browser.password.as_bytes());
        match open(open_req, self.scripts.clone()) {
            Ok(worker) => self.worker = Some(worker),
            Err(error) => self.apply_update(Update::Failed(error)),
        }
    }
    fn reconnect(
        &mut self,
        credentials: ReconnectCredentials,
        open: impl FnOnce(Open, PathBuf) -> Result<Handle, String>,
    ) {
        self.page = Page::Waiting;
        self.join_prompt = Some(JoinPrompt::Connecting);
        self.join_modal.open(None);
        self.press = None;
        self.browser.editing = false;
        self.browser.password_editing = false;
        match open(Open::Reconnect(credentials), self.scripts.clone()) {
            Ok(worker) => self.worker = Some(worker),
            Err(error) => self.apply_update(Update::Failed(error)),
        }
    }
    fn open_host_setup(&mut self) -> Result<(), String> {
        let maps = host_maps(
            &self.scripts,
            openmt2001::executable::release::Release::identify(&self.executable),
        )?;
        // 0x4a3c10/0x4a4630 share the profile session buffer with offline setup.
        let session_name = if self.save_root.as_os_str().is_empty() {
            self.name.clone()
        } else {
            let (session_name, notice) = crate::profile_settings::load_session_name_or_keep(
                &crate::profile_settings::session_name_path(&self.save_root),
                &self.name,
            );
            if let Some(text) = notice {
                self.user_notices.push(text);
            }
            session_name
        };
        let mut state = setup::State::open(
            self.catalog.clone(),
            &session_name,
            None,
            self.setup_panel.options(),
            |l| objective(&self.executable, &self.scripts, l),
        )?;
        if let Some(name) = &self.launch.session_name {
            state.set_session_name(name);
        }
        state.offer_maps(&maps)?;
        self.setup = Some(state);
        self.page = Page::Setup;
        Ok(())
    }
    fn probed(&mut self, selection: Selection) {
        self.worker = None;
        self.browser.map_missing = self.map_missing(&selection);
        if !self.browser.direct.contains(&selection.session) {
            // Explicitly probed sessions persist when LAN discovery expires.
            if self.browser.direct.len() >= discovery::MAX_SESSIONS {
                return;
            }
            self.browser.direct.push(selection.session);
        }
        if let Some(row) = self
            .browser
            .results
            .iter()
            .position(|r| r.session == selection.session)
        {
            self.browser.results[row].snapshot = selection.snapshot;
        } else {
            if self.browser.results.len() >= discovery::MAX_SESSIONS {
                if let Some(row) = self
                    .browser
                    .results
                    .iter()
                    .rposition(|r| !self.browser.direct.contains(&r.session))
                {
                    self.browser.results.remove(row);
                } else {
                    return;
                }
            }
            self.browser.results.push(selection);
        }
        self.browser.selected = None;
        self.browser.scroll.description_first = 0;
    }
    fn map_missing(&self, selection: &Selection) -> bool {
        let settings = &selection.snapshot.settings;
        match std::str::from_utf8(&settings.map)
            .map_err(|e| e.to_string())
            .and_then(|name| crate::skirmish_maps::local_checksum(&self.scripts, name))
        {
            Ok(checksum) => checksum != Some(settings.map_checksum),
            Err(error) => {
                fail(error);
                true
            }
        }
    }
    /// Show a map download step. The downloading status and overwrite question
    /// hold the waiting page; the two error notices are modal (0x450870, 0x450a30).
    pub fn map_notice(&mut self, status: MapStatus) {
        if matches!(status, MapStatus::Downloading | MapStatus::Overwrite) {
            self.map_prompt = Some(status);
            self.page = Page::Waiting;
            return;
        }
        let text = if status == MapStatus::AuthorityMissing {
            &self.map_notices.missing
        } else {
            &self.map_notices.write_failed
        };
        self.notice = Some(notice_line(text).iter().map(|&b| char::from(b)).collect());
    }
    fn map_label(&self, id: usize) -> Vec<u8> {
        self.strings
            .get(id)
            .and_then(|text| decode(&self.map, text).ok())
            .unwrap_or_default()
    }
    fn waiting_controls(&self) -> Vec<(usize, [f32; 4], Vec<u8>, bool)> {
        let cancel = [55., 395., 190., 430.];
        match self.map_prompt {
            Some(MapStatus::Overwrite) => vec![
                (7, cancel, self.map_label(MAP_OVERWRITE_YES), true),
                (
                    5,
                    [210., 395., 345., 430.],
                    self.map_label(MAP_OVERWRITE_NO),
                    true,
                ),
            ],
            Some(_) => vec![(5, cancel, self.map_label(MAP_CANCEL), true)],
            None => vec![(5, cancel, self.map_label(MAP_CANCEL), true)],
        }
    }
    pub fn finish(&mut self, error: Option<String>) {
        self.cancellation = None;
        self.request = None;
        self.busy = false;
        if let Some(error) = error {
            self.return_to_browser();
            if openmt2001::engine_wording::is_content_mismatch(&error) {
                self.notices.push((
                    openmt2001::engine_wording::VERSION_MISMATCH_TITLE,
                    openmt2001::engine_wording::game_content_differs_notice(),
                ));
            }
            fail(error);
        } else {
            self.visible = false;
        }
    }
    /// Lobby removal returns silently to the session list (0x450160).
    fn return_to_browser(&mut self) {
        self.worker = None;
        self.view = None;
        self.lobby_objective = None;
        self.visible = true;
        self.page = Page::Browser;
        self.browser.invalidate();
        self.browser.editing = false;
        self.browser.password_editing = false;
        self.map_prompt = None;
        self.clear_join_prompt();
        self.notice = None;
        self.press = None;
        self.chat_input.clear();
        self.name_input = None;
        self.name_submitted = false;
        self.lobby_focus = LobbyFocus::Chat;
    }
    pub fn advance_highlight(&mut self) {
        if self.visible && self.page == Page::Lobby {
            self.roster_panel.advance_highlight();
        }
    }
    pub fn poll(&mut self) {
        if self.visible && self.page == Page::Browser {
            if !self.browser.discovery_started {
                self.browser.discovery_started = true;
                match discovery::Browser::open() {
                    Ok(discovery) => self.browser.discovery = Some(discovery),
                    Err(error) => fail(error),
                }
            }
            if let Some(selections) = self
                .browser
                .discovery
                .as_ref()
                .and_then(discovery::Browser::poll)
            {
                self.browser.discovered(selections);
                let limit = self
                    .browser_panel
                    .limit(false, self.browser.results.len(), &[])
                    .unwrap_or(0);
                self.browser.scroll.first = self.browser.scroll.first.min(limit);
                if let Some(selection) = self
                    .browser
                    .selected
                    .and_then(|i| self.browser.results.get(i))
                {
                    self.browser.map_missing = self.map_missing(selection);
                }
            }
        } else {
            self.browser.stop_discovery();
        }
        while let Some(update) = self.worker.as_ref().and_then(Handle::poll) {
            self.apply_update(update);
        }
        if let Some(snapshot) = self.worker.as_ref().and_then(Handle::poll_snapshot) {
            self.name_input = None;
            self.name_submitted = false;
            self.lobby_focus = LobbyFocus::None;
            self.cancellation = self.worker.as_ref().map(Handle::cancellation);
            if let Some(worker) = self.worker.take() {
                self.clear_join_prompt();
                self.request = Some(crate::intro::connected_start::Request::Snapshot {
                    snapshot: Box::new(snapshot),
                    worker,
                });
                self.busy = true;
                self.page = Page::Waiting;
                self.map_prompt = None;
            }
        }
        if self.page != Page::Browser || !self.visible {
            self.browser.stop_discovery();
        }
    }
    fn apply_update(&mut self, update: Update) {
        match update {
            Update::Prepare(ticket) => {
                self.name_input = None;
                self.name_submitted = false;
                self.lobby_focus = LobbyFocus::Chat;
                self.cancellation = self.worker.as_ref().map(Handle::cancellation);
                let Some(worker) = self.worker.take() else {
                    return;
                };
                self.request = Some(crate::intro::connected_start::Request::Fresh {
                    ticket: Box::new(ticket),
                    worker,
                });
                self.busy = true;
                self.page = Page::Waiting;
                self.map_prompt = None;
            }
            Update::Map(status) => self.map_notice(status),
            Update::Validated => (),
            Update::Probed(selection) => {
                self.probed(selection);
            }
            Update::Lobby(mut view) => {
                let level = view.snapshot.settings.level;
                if self.lobby_objective.as_ref().map(|(id, _)| *id) != Some(level) {
                    let kind = self
                        .catalog
                        .find(level)
                        .ok_or("lobby scenario missing".into())
                        .and_then(|i| {
                            objective(&self.executable, &self.scripts, &self.catalog.levels[i])
                        });
                    self.lobby_objective = Some((level, kind));
                }
                // Ready belongs to this client and changes at the click
                // (0x4a1b40), before any roster acknowledgement arrives.
                // An older publication must not undo a later local toggle.
                if !view.host
                    && let Some(old) = &self.view
                    && !old.host
                    && old.local_peer == view.local_peer
                    && let Some(old_row) = old.snapshot.local_row(old.local_peer)
                    && let Some(row) = view.snapshot.local_row(view.local_peer)
                {
                    view.snapshot.rows[row].player.ready = old.snapshot.rows[old_row].player.ready;
                }
                if view.role() == JoinRole::Spectator {
                    self.name_input = None;
                    self.name_submitted = false;
                    self.lobby_focus = LobbyFocus::None;
                } else if view.snapshot.local_row(view.local_peer).is_none() {
                    self.name_input = None;
                    self.name_submitted = false;
                    self.lobby_focus = LobbyFocus::Chat;
                }
                if self.lobby_focus != LobbyFocus::Name
                    && let Some(row) = view.snapshot.local_row(view.local_peer)
                    && let Some(submitted) = self.name_input.as_ref()
                    && (submitted == &view.snapshot.rows[row].player.name
                        || (self.name_submitted
                            && !submitted.is_empty()
                            && view.snapshot.name_taken_elsewhere(row, submitted)))
                {
                    // Keep the submitted text visible until its publication
                    // arrives, rather than flashing the previous name; also
                    // accept the authority's numbered name on a collision.
                    self.name_input = None;
                    self.name_submitted = false;
                }
                // Ordinary roster refreshes must not cancel a held lobby button.
                if self.join_prompt.is_some() {
                    self.clear_join_prompt();
                }
                self.view = Some(view);
                self.page = Page::Lobby;
            }
            Update::Notice(message) => fail(message),
            Update::Refused(message) => {
                fail(&message);
                let rejected = self.worker.as_ref().and_then(Handle::rejected_reason);
                // A joining player has left the session; a host stays in its lobby.
                if !self.view.as_ref().is_some_and(|view| view.host) {
                    self.return_to_browser();
                }
                let title = match rejected {
                    Some(RejectReason::WrongPassword) => {
                        openmt2001::engine_wording::WRONG_PASSWORD_TITLE
                    }
                    Some(_) => openmt2001::engine_wording::JOIN_REFUSED_TITLE,
                    None => openmt2001::engine_wording::VERSION_MISMATCH_TITLE,
                };
                self.notices.push((title, message));
            }
            Update::Unreachable(message) => {
                fail(&message);
                self.return_to_browser();
                self.notices
                    .push((openmt2001::engine_wording::UNREACHABLE_TITLE, message));
            }
            Update::Removed => self.return_to_browser(),
            Update::Failed(message) => {
                let joining = self.join_prompt == Some(JoinPrompt::Connecting);
                let pointer = self.join_modal.pointer();
                self.return_to_browser();
                if joining {
                    self.join_prompt = Some(JoinPrompt::Failed);
                    self.join_modal.open(pointer);
                }
                fail(message);
            }
        }
    }
    fn browser_controls(&self) -> Vec<(usize, [f32; 4], Vec<u8>, bool)> {
        let busy = self.worker.is_some();
        let mut controls: Vec<(usize, [f32; 4], Vec<u8>, bool)> = [
            (0, Text::Host, !busy && !self.browser.join_only),
            (4, Text::Join, !busy && self.browser.selection().is_some()),
            (5, Text::Back, true),
        ]
        .into_iter()
        .map(|(id, text, enabled)| {
            (
                id,
                self.browser_panel.control_bounds(id),
                text.get(&self.strings).to_vec(),
                enabled,
            )
        })
        .collect();
        controls.push((
            9,
            self.browser_panel.control_bounds(9),
            openmt2001::prompt_format::map_text_lossy(b"Spectate", &self.map),
            !busy && self.browser.spectate_address().is_some(),
        ));
        controls.push((
            10,
            self.browser_panel.control_bounds(10),
            openmt2001::prompt_format::map_text_lossy(b"Reconnect", &self.map),
            !busy && self.reconnect_credentials.is_some(),
        ));
        controls
    }
    fn browser_rows(&self) -> Result<Vec<Vec<u8>>, String> {
        self.browser
            .results
            .iter()
            .map(|r| {
                Ok(openmt2001::prompt_format::map_text_lossy(
                    &session_row(&r.snapshot.settings.name, r.snapshot.settings.release),
                    &self.map,
                ))
            })
            .collect()
    }
    fn browser_info(&self) -> Result<[Vec<u8>; 5], String> {
        let Some(result) = self
            .browser
            .selected
            .and_then(|i| self.browser.results.get(i))
        else {
            return Ok(Default::default());
        };
        let settings = &result.snapshot.settings;
        let (title, description) = match self.catalog.find(settings.level) {
            Some(i) => match self.catalog.levels[i].labels() {
                Labels::Localized { title, description } => (
                    self.strings
                        .get(title as usize)
                        .cloned()
                        .unwrap_or_default(),
                    self.strings
                        .get(description as usize)
                        .cloned()
                        .unwrap_or_default(),
                ),
                Labels::Literal { title, description } => {
                    (encode(&self.map, &title)?, encode(&self.map, &description)?)
                }
            },
            None => Default::default(),
        };
        let players = result
            .snapshot
            .rows
            .iter()
            .filter(|r| matches!(r.player.kind, RowKind::Human | RowKind::Ai))
            .count();
        // Advertised places include computers, unlike human join admission.
        let capacity = result
            .snapshot
            .rows
            .iter()
            .filter(|r| r.player.kind != RowKind::Closed)
            .count();
        let difficulty = [Text::Easy, Text::Medium, Text::Hard]
            .get(settings.difficulty as usize)
            .map(|text| text.get(&self.strings).to_vec())
            .unwrap_or_default();
        Ok([
            openmt2001::prompt_format::map_text_lossy(&settings.map, &self.map),
            encode(&self.map, format!("{players}/{capacity}").as_bytes())?,
            title,
            difficulty,
            description,
        ])
    }
    fn start_available(&self) -> bool {
        let Some(view) = &self.view else {
            return false;
        };
        let snapshot = &view.snapshot;
        // Original status() enables Start from occupancy/readiness. The
        // click handler separately reads the text fields and refuses empties.
        snapshot.validate().is_ok()
            && snapshot
                .rows
                .iter()
                .filter(|r| matches!(r.player.kind, RowKind::Human | RowKind::Ai))
                .count()
                > 1
            && snapshot.rows.iter().all(|r| {
                !matches!(r.player.kind, RowKind::Human | RowKind::Ai)
                    || (r.player.ready && r.player.token >= 0)
            })
    }
    fn enabled(&self, id: usize) -> bool {
        let Some(view) = &self.view else {
            return false;
        };
        if view.role() == JoinRole::Spectator {
            return id == 24;
        }
        let local = view.snapshot.local_row(view.local_peer);
        match id {
            0..=11 => {
                let player = &view.snapshot.rows[id / 2].player;
                local == Some(id / 2) && (view.host || !player.ready)
                    || view.host && player.kind == RowKind::Ai
            }
            12..=17 => view.host && local != Some(id - 12),
            18..=23 => local == Some(id - 18),
            24 => true,
            25 => view.host && self.start_available(),
            _ => false,
        }
    }
    fn target(&self, p: [f32; 2]) -> Option<Target> {
        if self.join_modal.active() {
            return (!self.join_modal.blocked_by_right() && inside(self.join_button, p))
                .then_some(Target::JoinButton);
        }
        if self.notice.is_some() {
            return Some(Target::Browser(6));
        }
        match self.page {
            Page::Browser => self
                .browser_controls()
                .iter()
                .find(|(_, b, _, enabled)| *enabled && inside(*b, p))
                .map(|(id, ..)| Target::Browser(*id))
                .or_else(|| {
                    if self.worker.is_none() && inside(self.browser_panel.control_bounds(1), p) {
                        Some(Target::Browser(1))
                    } else if self.worker.is_none()
                        && inside(self.browser_panel.control_bounds(8), p)
                    {
                        Some(Target::Browser(8))
                    } else if self.worker.is_none() {
                        self.browser_panel
                            .scroll_hit(p)
                            .ok()
                            .flatten()
                            .filter(|a| self.browser_arrow_enabled(*a))
                            .map(Target::BrowserScroll)
                            .or_else(|| {
                                self.browser_panel
                                    .list_layout()
                                    .ok()?
                                    .hit(p, self.browser.scroll.first, self.browser.results.len())
                                    .map(Target::BrowserRow)
                            })
                    } else {
                        None
                    }
                }),
            Page::Setup => self
                .setup_panel
                .hit(self.setup.as_ref()?, p)
                .ok()?
                .map(Target::Setup),
            Page::Waiting => self
                .waiting_controls()
                .iter()
                .find(|(_, b, ..)| inside(*b, p))
                .map(|(id, ..)| Target::Browser(*id)),
            Page::Lobby => {
                let view = self.view.as_ref()?;
                if view.role() != JoinRole::Spectator {
                    if let Some(row) = view.snapshot.local_row(view.local_peer)
                        && inside(self.roster_panel.name_bounds(row).ok()?, p)
                    {
                        return Some(Target::Name);
                    }
                    if inside(self.roster_panel.chat_bounds().ok()?, p) {
                        return Some(Target::Chat);
                    }
                }
                for id in 0..26 {
                    if self.enabled(id) && inside(self.roster_panel.action_bounds(id).ok()?, p) {
                        return Some(Target::Lobby(id));
                    }
                }
                // AI names are labels; 0x49f5a0 has no row-difficulty action.
                None
            }
        }
    }
    pub fn hit(&self, p: [f32; 2]) -> Option<usize> {
        self.target(p).map(|_| 0)
    }
    /// Mode-3 browser, lobby and map-popup buttons (4a4c90/49f5a0/49f1e0).
    pub(crate) fn click_captures(&self, p: [f32; 2]) -> bool {
        !matches!(
            self.target(p),
            Some(Target::Setup(setup::Action::Difficulty(_)))
        )
    }
    pub(crate) fn click_target(&self, p: [f32; 2]) -> Option<usize> {
        if !self.visible || self.busy || self.setup_input.captured_track() || self.notice.is_some()
        {
            return None;
        }
        if self.browser_input.track.is_some() || self.browser_input.list_held {
            return None;
        }
        match self.target(p)? {
            Target::BrowserScroll(a) if a.part < 2 => {
                Some(200 + usize::from(a.description) * 2 + a.part)
            }
            Target::Browser(i) if matches!(i, 0 | 4 | 5 | 7 | 9 | 10) => Some(i),
            Target::Setup(action) => action.cue_id().map(|i| 100 + i),
            Target::Lobby(i) => Some(32 + i),
            _ => None,
        }
    }
    pub fn cancel_input(&mut self) {
        self.join_modal.cancel_pointer();
        self.press = None;
        self.setup_input.cancel();
        self.browser_input = BrowserInput::default();
    }
    fn browser_arrow_enabled(&self, a: browser_panel::ScrollAction) -> bool {
        self.browser_info()
            .and_then(|info| {
                self.browser_panel
                    .limit(a.description, self.browser.results.len(), &info[4])
            })
            .is_ok_and(|max| max > 0)
    }
    // 42eae0 latches the first held pass even over blank list space;
    // 4a63a0 updates the preview. Moving to another row cannot select again.
    fn sample_browser(&mut self, p: Option<[f32; 2]>, down: bool, service: bool) {
        if !down {
            self.browser_input = BrowserInput::default();
            return;
        }
        let press = !self.browser_input.down;
        self.browser_input.down = down;
        self.browser_input.point = p;
        if !self.visible
            || self.busy
            || self.page != Page::Browser
            || self.worker.is_some()
            || self.notice.is_some()
        {
            self.browser_input.list_held = false;
            self.browser_input.track = None;
            self.browser_input.picker.cancel();
            return;
        }
        if let Some(track) = self.browser_input.track {
            if service {
                self.activate(Some(Target::BrowserScroll(track)), p);
            }
            return;
        }
        if self.browser_input.list_held {
            return; // 0x42e410 retains the whole list until release.
        }
        let target = p.and_then(|p| self.target(p));
        if self.browser_input.picker.retain_button(
            matches!(target, Some(Target::Browser(0 | 4 | 5 | 7 | 9 | 10))),
            press || service,
        ) {
            return;
        }
        if !self.browser_input.picker.captured() && service {
            if let Some(Target::BrowserScroll(a)) = target
                && a.part == 2
            {
                self.browser_input.track = Some(a);
                self.activate(target, p);
                return;
            }
            if p.is_some_and(|p| self.browser_panel.list_contains(p)) {
                self.browser_input.list_held = true;
                if matches!(target, Some(Target::BrowserRow(_))) {
                    self.activate(target, p);
                }
                return;
            }
        }
        let arrow = match target {
            Some(Target::BrowserScroll(a)) if a.part < 2 => Some((
                (0, usize::from(a.description) * 2 + a.part),
                crate::menu::PickerControl::ScrollArrow(usize::from(a.description)),
            )),
            _ => None,
        };
        if let Some((_, id)) = self
            .browser_input
            .picker
            .sample_target(arrow, service, press)
        {
            self.activate(
                Some(Target::BrowserScroll(browser_panel::ScrollAction {
                    description: id / 2 != 0,
                    part: id % 2,
                })),
                p,
            );
        }
    }
    fn sample_setup(&mut self, p: Option<[f32; 2]>, down: bool, service: bool) {
        if !self.visible || self.busy || self.page != Page::Setup || self.notice.is_some() {
            self.setup_input.cancel();
            return;
        }
        if let Some(state) = self.setup.as_mut()
            && let Err(e) =
                self.setup_input
                    .sample(&self.setup_panel, state, p, down, service, &mut |l| {
                        objective(&self.executable, &self.scripts, l)
                    })
        {
            fail(e);
        }
    }
    pub fn service_held(&mut self) {
        self.sample_setup(self.setup_input.point, self.setup_input.down, true);
        self.sample_browser(self.browser_input.point, self.browser_input.down, true);
    }
    pub fn pointer(&mut self, p: [f32; 2]) {
        if self.join_modal.active() {
            self.join_modal.cursor(p);
            return;
        }
        self.sample_setup(Some(p), self.setup_input.down, false);
        self.sample_browser(Some(p), self.browser_input.down, false);
    }
    pub fn mouse(&mut self, p: Option<[f32; 2]>, down: bool) {
        let target = p.and_then(|p| self.target(p));
        if self.join_modal.active() {
            if let Some(p) = p {
                self.join_modal.cursor(p);
            }
            let hit = (target == Some(Target::JoinButton)).then_some(0);
            if self.join_modal.left(down, hit).is_some() {
                self.back();
            }
            return;
        }
        self.sample_setup(p, down, false);
        if down {
            self.press = target;
            self.sample_browser(p, true, false);
            if self.page == Page::Lobby && self.notice.is_none() {
                self.lobby_focus = match target {
                    Some(Target::Name) => {
                        self.focus_name();
                        LobbyFocus::Name
                    }
                    Some(Target::Chat) => LobbyFocus::Chat,
                    _ => LobbyFocus::None,
                };
            }
            if let Some(p) = p {
                self.pointer(p);
            }
        } else {
            self.sample_browser(p, false, false);
            if self
                .press
                .take()
                .is_some_and(|origin| Some(origin) == target)
                && !matches!(target, Some(Target::Setup(a)) if !a.release_button())
                && !matches!(
                    target,
                    Some(Target::BrowserRow(_) | Target::BrowserScroll(_))
                )
            {
                self.activate(target, p);
            }
        }
    }
    fn activate(&mut self, target: Option<Target>, p: Option<[f32; 2]>) {
        if self.notice.take().is_some() {
            return;
        }
        if let Err(e) = self.activate_inner(target, p) {
            fail(e);
        }
    }
    fn activate_inner(
        &mut self,
        target: Option<Target>,
        p: Option<[f32; 2]>,
    ) -> Result<(), String> {
        match target {
            Some(Target::Name) => (),
            Some(Target::Browser(0)) if !self.browser.join_only => self.open_host_setup()?,
            Some(Target::Browser(1)) => {
                self.browser.editing = true;
                self.browser.password_editing = false;
            }
            Some(Target::Browser(8)) => {
                self.browser.password_editing = true;
                self.browser.editing = false;
            }
            Some(Target::Browser(2)) => {
                let address = direct_address(&self.browser.address, self.browser.port)?;
                self.browser.selected = None;
                self.browser.scroll.description_first = 0;
                self.browser.editing = false;
                self.browser.password_editing = false;
                self.worker = Some(Handle::open(Open::Probe(address))?);
            }
            Some(Target::BrowserRow(row)) => {
                if let Some(result) = self.browser.results.get(row) {
                    self.browser.map_missing = self.map_missing(result);
                    self.browser.address = result.address.to_string();
                    self.browser.selected = Some(row);
                    self.browser.editing = false;
                    self.browser.password_editing = false;
                    self.browser.scroll.description_first = 0;
                }
            }
            Some(Target::BrowserScroll(action)) => {
                let info = self.browser_info()?;
                self.browser_panel.activate_scroll(
                    &mut self.browser.scroll,
                    action,
                    p.unwrap_or_default(),
                    self.browser.results.len(),
                    &info[4],
                )?;
            }
            Some(Target::Browser(4)) => {
                let selection = self
                    .browser
                    .selection()
                    .ok_or("Select a probed session with an open slot.")?
                    .clone();
                self.join(selection, Handle::open_with_scripts);
            }
            // No to the overwrite question, or Cancel while downloading, leaves
            // the session and keeps the local map (0x49f130, 0x49f190).
            Some(Target::Browser(5)) => self.back(),
            Some(Target::Browser(7)) => {
                self.worker.as_ref().ok_or("Lobby closed")?.download_map()?
            }
            Some(Target::Browser(9)) => {
                let address = self
                    .browser
                    .spectate_address()
                    .ok_or("Select a session or enter a host IP address to spectate.")?;
                self.spectate(address, Handle::open_with_scripts);
            }
            Some(Target::Browser(10)) => {
                let creds = self
                    .reconnect_credentials
                    .clone()
                    .ok_or("No previous multiplayer session available to reconnect.")?;
                self.reconnect(creds, Handle::open_with_scripts);
            }
            Some(Target::Setup(action)) => {
                let state = self.setup.as_mut().ok_or("Setup missing")?;
                let outcome = if let Some(p) = p {
                    self.setup_panel.activate(state, action, p, &mut |l| {
                        objective(&self.executable, &self.scripts, l)
                    })?
                } else {
                    self.setup_panel
                        .keyboard_activate(state, action, &mut |l| {
                            objective(&self.executable, &self.scripts, l)
                        })?
                };
                match outcome {
                    setup::Outcome::Back => self.page = Page::Browser,
                    setup::Outcome::Roster(h) => {
                        if !self.save_root.as_os_str().is_empty() {
                            crate::profile_settings::save_session_name(
                                &crate::profile_settings::session_name_path(&self.save_root),
                                &h.session_name,
                            )?;
                        }
                        self.lobby_objective = Some((h.level_id, Ok(h.objective_kind)));
                        let settings = Settings {
                            name: h.session_name,
                            level: h.level_id,
                            parameter_bits: h.objective_target.to_bits(),
                            difficulty: h.difficulty as u8,
                            map: h.map,
                            map_checksum: 0,
                            release: self.release,
                        };
                        self.worker = Some(Handle::open_with_scripts(
                            Open::Host {
                                address: host_address(self.browser.port),
                                snapshot: Snapshot::host(settings, self.name.clone(), self.token)
                                    .map_err(|e| e.to_string())?,
                                token_names: self.token_names.clone(),
                            }
                            .with_password(self.browser.password.as_bytes()),
                            self.scripts.clone(),
                        )?);
                        self.page = Page::Waiting;
                    }
                    _ => (),
                }
            }
            Some(Target::Lobby(24)) => self.back(),
            Some(Target::Lobby(id)) if self.enabled(id) => {
                let action = match id {
                    0..=11 => Action::Character {
                        row: id / 2,
                        direction: if id % 2 == 0 { -1 } else { 1 },
                    },
                    12..=17 => Action::Kind(id - 12),
                    18..=23 => Action::Ready,
                    25 => Action::Start,
                    _ => return Ok(()),
                };
                let worker = self.worker.as_ref().ok_or("Lobby closed")?;
                if action == Action::Start {
                    worker.start_with_name(self.name_input.clone())?;
                } else {
                    worker.action(action)?;
                }
                if action == Action::Ready
                    && let Some(view) = self.view.as_mut().filter(|view| !view.host)
                    && let Some(row) = view.snapshot.local_row(view.local_peer)
                {
                    view.snapshot.rows[row].player.ready = !view.snapshot.rows[row].player.ready;
                }
            }
            _ => (),
        }
        if self.page != Page::Browser || !self.visible {
            self.browser.stop_discovery();
        }
        self.press = None;
        Ok(())
    }
    fn focus_name(&mut self) {
        self.name_submitted = false;
        if self.name_input.is_none()
            && let Some(view) = &self.view
            && let Some(row) = view.snapshot.local_row(view.local_peer)
        {
            self.name_input = Some(view.snapshot.rows[row].player.name.clone());
        }
    }
    fn commit_name(&mut self) {
        self.lobby_focus = LobbyFocus::None;
        if let Some(name) = self.name_input.clone()
            && let Some(worker) = &self.worker
        {
            self.name_submitted = true;
            if let Err(error) = worker.rename(name) {
                self.name_submitted = false;
                fail(error);
            }
        }
    }
    /// Return publishes a focused name and releases the keyboard (443aa0).
    /// Lobby chat submits its text and stays focused.
    pub fn commit_text(&mut self) {
        match self.page {
            Page::Browser if self.browser.password_editing && self.worker.is_none() => {
                self.browser.password_editing = false;
                if self.browser.selection().is_none()
                    && direct_address(&self.browser.address, self.browser.port).is_ok()
                    && let Err(error) = self.activate_inner(Some(Target::Browser(2)), None)
                {
                    fail(error);
                }
            }
            Page::Browser if self.is_editing() => {
                if let Err(error) = self.activate_inner(Some(Target::Browser(2)), None) {
                    fail(error);
                }
            }
            Page::Lobby if self.lobby_focus == LobbyFocus::Name => self.commit_name(),
            Page::Lobby if self.lobby_focus == LobbyFocus::Chat => {
                let text = std::mem::take(&mut self.chat_input);
                if let Some(worker) = &self.worker
                    && let Err(error) = worker.submit_chat(text, None)
                {
                    fail(error);
                }
            }
            Page::Setup => {
                if let Some(setup) = &mut self.setup {
                    if setup.name_focused
                        && !self.save_root.as_os_str().is_empty()
                        && let Err(error) = crate::profile_settings::save_session_name(
                            &crate::profile_settings::session_name_path(&self.save_root),
                            setup.session_name(),
                        )
                    {
                        fail(error);
                    }
                    setup.name_focused = false;
                }
            }
            _ => (),
        }
    }
    pub fn is_editing(&self) -> bool {
        if self.join_prompt.is_some() {
            return false;
        }
        match self.page {
            Page::Browser => {
                (self.browser.editing || self.browser.password_editing) && self.worker.is_none()
            }
            Page::Setup => self.setup.as_ref().is_some_and(|s| s.name_focused),
            Page::Lobby => self.lobby_focus != LobbyFocus::None,
            _ => false,
        }
    }
    pub fn text(&mut self, text: &str) {
        if self.notice.is_some() || self.join_prompt.is_some() {
            return;
        }
        if self.page == Page::Lobby {
            if self.lobby_focus == LobbyFocus::Name
                && let Some(name) = &mut self.name_input
            {
                crate::chat_panel::append_text(name, text, 31, 80, |candidate| {
                    self.roster_panel
                        .name_text_width(&encode(&self.map, candidate)?)
                });
                return;
            }
            if self.lobby_focus == LobbyFocus::Chat {
                type_chat_text(&mut self.chat_input, text, |candidate| {
                    self.roster_panel
                        .chat_text_width(&encode(&self.map, candidate)?)
                });
            }
        } else if self.page == Page::Setup {
            if let Some(s) = &mut self.setup {
                s.text(text);
            }
        } else if self.browser.password_editing && self.worker.is_none() {
            self.browser.password.extend(
                text.chars()
                    .filter(|c| c.is_ascii() && !c.is_ascii_control())
                    .take(MAX_PASSWORD_LEN.saturating_sub(self.browser.password.len())),
            );
        } else if self.is_editing() {
            self.browser.selected = None;
            self.browser.scroll.description_first = 0;
            self.browser.address.extend(
                text.chars()
                    .filter(|c| c.is_ascii_graphic())
                    .take(64usize.saturating_sub(self.browser.address.len())),
            );
        }
    }
    pub fn erase(&mut self) {
        if self.page == Page::Lobby {
            if self.lobby_focus == LobbyFocus::Name
                && let Some(name) = &mut self.name_input
            {
                name.pop();
                return;
            }
            if self.lobby_focus == LobbyFocus::Chat {
                self.chat_input.pop();
            }
            return;
        }
        if self.page == Page::Setup {
            if let Some(s) = &mut self.setup {
                s.backspace();
            }
        } else if self.browser.password_editing && self.worker.is_none() {
            self.browser.password.pop();
        } else if self.is_editing() {
            self.browser.selected = None;
            self.browser.scroll.description_first = 0;
            self.browser.address.pop();
        }
    }
    pub fn scroll(&mut self, p: Option<[f32; 2]>, delta: i32) {
        if self.join_prompt.is_some() {
            return;
        }
        if self.page == Page::Browser
            && let Some(p) = p
        {
            let result = self.browser_info().and_then(|info| {
                self.browser_panel.wheel(
                    &mut self.browser.scroll,
                    p,
                    delta,
                    self.browser.results.len(),
                    &info[4],
                )
            });
            if let Err(error) = result {
                fail(error);
            }
        }
        if self.page == Page::Setup
            && let (Some(s), Some(p)) = (&mut self.setup, p)
            && let Err(e) = self.setup_panel.scroll(s, p, delta)
        {
            fail(e);
        }
    }
    pub fn back(&mut self) {
        if self.join_prompt.is_some() {
            // 0x4a6260 retires the pending connection and releases the modal;
            // unlike 0x4a62a0's failure path, it leaves the selection intact.
            self.worker = None;
            self.clear_join_prompt();
            self.page = Page::Browser;
            self.browser.editing = false;
            return;
        }
        if self.notice.take().is_some() {
            return;
        }
        if let Some(cancellation) = self.cancellation.take() {
            cancellation.cancel();
        }
        self.request = None;
        self.busy = false;
        self.chat_input.clear();
        self.name_input = None;
        self.name_submitted = false;
        self.lobby_focus = LobbyFocus::Chat;
        self.worker = None;
        self.view = None;
        self.lobby_objective = None;
        self.press = None;
        self.map_prompt = None;
        self.browser.invalidate();
        self.browser.editing = false;
        self.browser.password_editing = false;
        if self.page == Page::Browser {
            self.visible = false;
        } else {
            self.page = Page::Browser;
        }
    }
    fn title(&self, level: u32) -> Result<Vec<u8>, String> {
        let Some(level) = self.catalog.find(level).map(|i| &self.catalog.levels[i]) else {
            return Ok(Vec::new());
        };
        match level.labels() {
            Labels::Localized { title, .. } => self
                .strings
                .get(title as usize)
                .cloned()
                .ok_or("Scenario title missing".into()),
            Labels::Literal { title, .. } => encode(&self.map, &title),
        }
    }
    fn lobby_difficulty(&self, settings: &Settings) -> Result<Vec<u8>, String> {
        let kind = self
            .lobby_objective
            .as_ref()
            .filter(|(level, _)| *level == settings.level)
            .ok_or("lobby objective missing")?
            .1
            .as_ref()
            .map_err(Clone::clone)?;
        roster::difficulty_caption(
            &self.strings,
            u32::from(settings.difficulty),
            *kind,
            f32::from_bits(settings.parameter_bits),
        )
    }
    pub fn draw(
        &self,
        renderer: &Renderer,
        p: Option<[f32; 2]>,
        pressed: bool,
        panel_alpha: u8,
    ) -> Result<PreparedScene, String> {
        if self.page == Page::Setup {
            return self.setup_panel.draw(
                self.setup.as_ref().ok_or("Setup missing")?,
                renderer,
                p,
                pressed,
                None,
                panel_alpha,
            );
        }
        if let Some(view) = self.view.as_ref().filter(|_| self.page == Page::Lobby) {
            let rows = std::array::from_fn(|i| {
                let row = &view.snapshot.rows[i];
                Participant {
                    kind: match row.player.kind {
                        RowKind::Human => Kind::Human,
                        RowKind::Ai => Kind::Ai,
                        _ => Kind::Empty,
                    },
                    token: usize::try_from(row.player.token).ok(),
                    name: if row.peer == Some(view.local_peer) {
                        self.name_input.as_ref().unwrap_or(&row.player.name).clone()
                    } else {
                        row.player.name.clone()
                    },
                    ready: row.player.ready,
                    difficulty: row.difficulty as i32,
                }
            });
            let title = self.title(view.snapshot.settings.level)?;
            // A caption must never take the lobby down (a peer may not have the
            // script yet): fall back to the standalone difficulty row.
            let difficulty = self
                .lobby_difficulty(&view.snapshot.settings)
                .or_else(|_| {
                    [1654, 1655, 1658]
                        .get(view.snapshot.settings.difficulty as usize)
                        .and_then(|&id: &usize| self.strings.get(id).cloned())
                        .ok_or_else(|| "lobby difficulty label missing".to_string())
                })?;
            let selected = match p.and_then(|p| self.target(p)) {
                Some(Target::Lobby(id)) => Some(id),
                _ => None,
            };
            let chat = self.worker.as_ref().and_then(Handle::chat_view);
            return self.roster_panel.draw_rows(
                renderer,
                selected,
                pressed,
                [&title, &difficulty],
                |b| Ok(openmt2001::prompt_format::map_text_lossy(b, &self.map)),
                roster::Presentation {
                    chat: chat
                        .as_ref()
                        .map(|c| (c.lines.as_slice(), self.chat_input.as_slice())),
                    network_host: Some(view.host),
                    visible: true,
                    name_focused: self.lobby_focus == LobbyFocus::Name,
                    chat_focused: self.lobby_focus == LobbyFocus::Chat,
                    rows: &rows,
                    enabled: std::array::from_fn(|id| self.enabled(id)),
                    start_enabled: self.start_available(),
                    local_row: view.snapshot.local_row(view.local_peer).unwrap_or(0),
                    closed: std::array::from_fn(|i| {
                        view.snapshot.rows[i].player.kind == RowKind::Closed
                    }),
                },
                panel_alpha,
            );
        }
        let controls = if self.page == Page::Waiting {
            self.waiting_controls()
        } else {
            self.browser_controls()
        };
        if self.page == Page::Browser || self.join_prompt.is_some() {
            let controls = self.browser_controls();
            let masked = masked_password(&self.browser.password);
            return self.browser_panel.draw(
                renderer,
                browser_panel::Presentation {
                    ui_tick: self.roster_panel.ui_tick,
                    strings: &self.strings,
                    controls: &controls,
                    address: &encode(&self.map, self.browser.address.as_bytes())?,
                    editing: self.browser.editing,
                    password_masked: &encode(&self.map, &masked)?,
                    password_editing: self.browser.password_editing,
                    probing: self.worker.is_some(),
                    rows: &self.browser_rows()?,
                    selected: self.browser.selected,
                    scroll: &self.browser.scroll,
                    scroll_press: match self.press {
                        Some(Target::BrowserScroll(action)) => Some(action),
                        _ => None,
                    },
                    map_missing: self.browser.map_missing,
                    info: &self.browser_info()?,
                    pointer: p.filter(|_| !self.join_modal.active()),
                    pressed: pressed && !self.join_modal.active(),
                    panel_alpha,
                },
            );
        }
        let mut lines = Vec::new();
        let mut heading = Text::Title.get(&self.strings).to_vec();
        if let Some(status) = self.map_prompt {
            lines.push(notice_line(if status == MapStatus::Overwrite {
                &self.map_notices.overwrite
            } else {
                &self.map_notices.downloading
            }));
            heading = self.map_label(MAP_POPUP_TITLE);
        }
        let selected = match p.and_then(|p| self.target(p)) {
            Some(Target::Browser(id)) => Some(id),
            _ => None,
        };
        self.roster_panel.browser(
            renderer,
            &decode(&self.map, &heading)?,
            &lines,
            &controls,
            selected,
            pressed,
            |b| encode(&self.map, b),
        )
    }
}
/// The map list the host setup offers. A game version that never had the
/// multiplayer map folder is complete without it and raises no notice.
fn host_maps(
    scripts: &Path,
    release: openmt2001::executable::release::Release,
) -> Result<crate::skirmish_maps::Catalog, String> {
    crate::skirmish_maps::Catalog::discover_for(scripts, release)
}

#[cfg(test)]
mod maps_notice_tests {
    use super::*;
    use openmt2001::executable::{notice::Report, release::Release};
    #[test]
    fn host_setup_raises_no_maps_notice_for_older_versions() {
        for (release, expected) in [
            (Release::V1_0, false),
            (Release::V1_2, false),
            (Release::V1_3, false),
            (Release::V1_4, true),
            (Release::Unrecognized, true),
        ] {
            let scripts = tempfile::tempdir().unwrap();
            let report = Report::default();
            let _scope = report.enter();
            assert!(host_maps(scripts.path(), release).unwrap().hub_owned());
            let raised = report
                .notices()
                .iter()
                .any(|n| n.feature == "Optional maps");
            assert_eq!(raised, expected, "{release:?}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lobby_difficulty_caption_uses_current_host_and_joined_snapshots_without_script_rescans() {
        let mut route = test_route();
        route.strings[0] = route.map.clone();
        route.strings[2243] = encode(&route.map, b"$").unwrap();
        route.strings[2244] = vec![b'L'];
        for kind in 0..=6 {
            let currency = matches!(kind, 3 | 5);
            for id in [1654, 1655, 1658] {
                route.strings[id] =
                    encode(&route.map, if currency { b"Goal %s" } else { b"Goal %d" }).unwrap();
            }
            route.lobby_objective = Some((300001, Ok(kind)));
            for host in [true, false] {
                let mut view = View {
                    snapshot: probe_selection(b"empty.lua", 2310).snapshot,
                    local_peer: 0,
                    host,
                    address: "127.0.0.1:2310".parse().unwrap(),
                };
                for (difficulty, target) in [(0, 3210.75f32), (2, 6540.75)] {
                    view.snapshot.settings.difficulty = difficulty;
                    view.snapshot.settings.parameter_bits = target.to_bits();
                    route.apply_update(Update::Lobby(view.clone()));
                    let settings = &route.view.as_ref().unwrap().snapshot.settings;
                    let value = if currency {
                        format!("${}", target as i32)
                    } else {
                        (target as i32).to_string()
                    };
                    assert_eq!(
                        route.lobby_difficulty(settings).unwrap(),
                        encode(&route.map, format!("Goal {value}").as_bytes()).unwrap()
                    );
                }
            }
        }
    }
    pub(super) struct Maps(pub(super) PathBuf);
    impl Maps {
        pub(super) fn new() -> Self {
            let root = openmt2001::fixtures::unique_scratch("multiplayer-launch");
            std::fs::create_dir_all(root.join("MAPS/Multiplayer")).unwrap();
            Self(root)
        }
        fn pair(&self, name: &str) {
            std::fs::write(self.0.join("MAPS").join(name), b"map").unwrap();
            std::fs::write(self.0.join("MAPS/Multiplayer").join(name), b"map").unwrap();
        }
    }
    impl Drop for Maps {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }
    pub(super) fn probe_selection(map: &[u8], port: u16) -> Selection {
        Selection {
            address: (std::net::Ipv4Addr::LOCALHOST, port).into(),
            session: {
                let mut session = [1; 16];
                session[..2].copy_from_slice(&port.to_le_bytes());
                session
            },
            snapshot: Snapshot::host(
                Settings {
                    name: b"Test session".to_vec(),
                    level: 300001,
                    parameter_bits: 10000f32.to_bits(),
                    difficulty: 0,
                    map: map.to_vec(),
                    map_checksum: openmt2001::network::map_transfer::checksum(b"map"),
                    release: openmt2001::executable::release::Release::V1_4,
                },
                b"Host".to_vec(),
                0,
            )
            .unwrap(),
        }
    }
    #[test]
    fn multiplayer_launch_host_opens_existing_setup_and_port_is_retained() {
        let maps = Maps::new();
        maps.pair("empty.lua");
        let mut route = test_route();
        route.scripts = maps.0.clone();
        route.configure_launch(Options {
            mode: Some(Mode::Host),
            port: 2510,
            session_name: Some(b"Game night".to_vec()),
            ..Options::default()
        });
        route.open(Catalog::default(), b"Player", 2, PathBuf::new());
        assert!(route.page == Page::Setup);
        assert!(route.setup.is_some());
        assert_eq!(host_address(route.browser.port).port(), 2510);
        assert!(route.notice.is_none());
        // The launch redirect runs once; later manual entry opens the browser.
        route.open(Catalog::default(), b"Player", 2, PathBuf::new());
        assert!(route.page == Page::Browser);
    }
    #[test]
    fn multiplayer_launch_join_probes_with_host_disabled_after_the_result_arrives() {
        let maps = Maps::new();
        maps.pair("empty.lua");
        let mut route = test_route();
        route.scripts = maps.0.clone();
        route.configure_launch(Options {
            mode: Some(Mode::Join("127.0.0.1".parse().unwrap())),
            port: 2510,
            ..Options::default()
        });
        route.open(Catalog::default(), b"Player", 2, PathBuf::new());
        assert!(route.page == Page::Browser);
        assert_eq!(route.browser.address, "127.0.0.1:2510");
        assert!(route.worker.is_some());
        route.probed(probe_selection(b"empty.lua", 2510));
        assert!(
            !route
                .browser_controls()
                .iter()
                .find(|c| c.0 == 0)
                .unwrap()
                .3
        );
        route
            .activate_inner(Some(Target::Browser(0)), None)
            .unwrap();
        assert!(route.page == Page::Browser);
        route
            .activate_inner(Some(Target::BrowserRow(0)), None)
            .unwrap();
        assert!(route.browser.selection().is_some());
        route.open(Catalog::default(), b"Player", 2, PathBuf::new());
        assert!(
            route
                .browser_controls()
                .iter()
                .find(|c| c.0 == 0)
                .unwrap()
                .3
        );
    }
    #[test]
    fn multiplayer_probe_marks_a_map_missing_until_both_local_copies_exist() {
        let maps = Maps::new();
        let mut route = test_route();
        route.scripts = maps.0.clone();
        route.probed(probe_selection(b"custom.lua", 2310));
        assert!(route.browser.map_missing);
        std::fs::write(maps.0.join("MAPS/custom.lua"), b"map").unwrap();
        route.probed(probe_selection(b"custom.lua", 2310));
        assert!(
            route.browser.map_missing,
            "launch copy alone is not installed"
        );
        maps.pair("custom.lua");
        route.probed(probe_selection(b"CUSTOM.LUA", 2310));
        assert!(
            !route.browser.map_missing,
            "Windows map lookup ignores case"
        );
        route.browser.selected = Some(0);
        assert!(
            !route.browser.map_missing,
            "selection does not change the condition"
        );
        route.browser.invalidate();
        assert!(!route.browser.map_missing);
        route.probed(probe_selection(b"../custom.lua", 2310));
        assert!(route.browser.map_missing);
        assert!(
            route.notice.is_none(),
            "bad metadata is logged, never drawn"
        );
    }
    #[test]
    fn multiplayer_probe_compares_content_checksum_after_matching_the_name() {
        let maps = Maps::new();
        let mut route = test_route();
        route.scripts = maps.0.clone();
        let selection = probe_selection(b"custom.lua", 2310);
        route.probed(selection.clone());
        assert!(route.browser.map_missing, "absent map");
        maps.pair("custom.lua");
        std::fs::write(maps.0.join("MAPS/custom.lua"), b"different").unwrap();
        route.probed(selection.clone());
        assert!(
            route.browser.map_missing,
            "same name with different contents"
        );
        maps.pair("custom.lua");
        route.probed(selection);
        assert!(!route.browser.map_missing, "matching contents");
        assert_eq!(
            route.browser.results.len(),
            1,
            "reprobe replaces the same address"
        );
        route.probed(probe_selection(b"custom.lua", 2311));
        assert_eq!(
            route.browser.results.len(),
            2,
            "distinct manual addresses stay listed"
        );
        route
            .activate_inner(Some(Target::BrowserRow(0)), None)
            .unwrap();
        assert_eq!(route.browser.selection().unwrap().address.port(), 2310);
    }
    #[test]
    fn session_row_uses_the_original_two_decimal_version_format() {
        assert_eq!(
            session_row(b"Player one", Release::V1_4),
            b"Player one (v1.40)"
        );
        assert_eq!(session_row(b"Old", Release::V1_3), b"Old (v1.30)");
        assert_eq!(session_row(b"Old", Release::V1_0), b"Old (v1.00)");
    }
    #[test]
    fn direct_ip_default_port_and_explicit_override() {
        assert_eq!(host_address(DEFAULT_PORT).port(), 2310);
        assert_eq!(
            direct_address("127.0.0.1", DEFAULT_PORT).unwrap().port(),
            2310
        );
        assert_eq!(direct_address("::1", DEFAULT_PORT).unwrap().port(), 2310);
        assert_eq!(
            direct_address("127.0.0.1:2500", DEFAULT_PORT)
                .unwrap()
                .port(),
            2500
        );
        assert!(direct_address("invalid", DEFAULT_PORT).is_err());
        assert_eq!(direct_address("127.0.0.1", 2510).unwrap().port(), 2510);
        assert_eq!(direct_address("127.0.0.1:2500", 2510).unwrap().port(), 2500);
    }
    #[test]
    fn browser_controls_use_language_ids_and_join_needs_selection() {
        let mut route = test_route();
        route.strings = (0..2240).map(|id| format!("id{id}").into_bytes()).collect();
        for (id, expected) in [(0, 0x6a5), (4, 0x6a4), (5, 0x59f)] {
            let control = route
                .browser_controls()
                .into_iter()
                .find(|c| c.0 == id)
                .unwrap();
            assert_eq!(control.2, format!("id{expected}").as_bytes());
            assert_eq!(control.3, id != 4);
        }
    }
    #[test]
    fn waiting_cancel_uses_language_id_even_without_a_map_prompt() {
        let mut route = test_route();
        route.strings[0x59c] = encode(&route.map, b"localized cancel").unwrap();
        assert_eq!(route.waiting_controls()[0].2, b"localized cancel");
        for (prompt, ids) in [
            (MapStatus::Downloading, vec![0x59c]),
            (MapStatus::Overwrite, vec![0x664, 0x665]),
        ] {
            route.map_prompt = Some(prompt);
            for id in &ids {
                route.strings[*id] = encode(&route.map, format!("id{id}").as_bytes()).unwrap();
            }
            let controls = route.waiting_controls();
            for (control, id) in controls.iter().zip(ids) {
                assert_eq!(control.2, format!("id{id}").as_bytes());
            }
        }
    }
    #[test]
    fn selected_session_fills_map_players_localized_scenario_difficulty_and_description() {
        let mut route = test_route();
        route
            .catalog
            .register(
                openmt2001::level_catalog::Registration {
                    id: 300001,
                    directory: b"net1".to_vec(),
                    labels: Labels::Localized {
                        title: 101,
                        description: 102,
                    },
                    checksum: 0,
                },
                false,
                true,
            )
            .unwrap();
        route.strings[101] = vec![21, 22];
        route.strings[102] = vec![23, 24];
        for id in [1654, 1655, 1658] {
            route.strings[id] = vec![(id - 1600) as u8];
        }
        route.browser.address = "127.0.0.1:2310".into();
        route.browser.results.push(Selection {
            address: route.browser.address.parse().unwrap(),
            session: [1; 16],
            snapshot: Snapshot::host(
                Settings {
                    name: b"Player one".to_vec(),
                    level: 300001,
                    parameter_bits: 10000f32.to_bits(),
                    difficulty: 0,
                    map: b"empty.lua".to_vec(),
                    map_checksum: 0,
                    release: openmt2001::executable::release::Release::V1_4,
                },
                b"Host".to_vec(),
                0,
            )
            .unwrap(),
        });
        assert_eq!(
            route.browser_info().unwrap(),
            std::array::from_fn::<_, 5, _>(|_| Vec::<u8>::new())
        );
        route
            .activate_inner(Some(Target::BrowserRow(0)), None)
            .unwrap();
        assert!(
            route
                .browser_controls()
                .iter()
                .find(|c| c.0 == 4)
                .unwrap()
                .3
        );
        for (difficulty, id) in [1654, 1655, 1658].into_iter().enumerate() {
            route
                .browser
                .results
                .first_mut()
                .unwrap()
                .snapshot
                .settings
                .difficulty = difficulty as u8;
            let info = route.browser_info().unwrap();
            assert_eq!(
                info,
                [
                    encode(&route.map, b"empty.lua").unwrap(),
                    encode(&route.map, b"1/6").unwrap(),
                    route.strings[101].clone(),
                    route.strings[id].clone(),
                    route.strings[102].clone()
                ]
            );
        }
        route.catalog.levels.clear();
        route
            .catalog
            .register(
                openmt2001::level_catalog::Registration {
                    id: 300001,
                    directory: b"net1".to_vec(),
                    labels: Labels::Literal {
                        title: b"Custom scenario".to_vec(),
                        description: b"Custom description".to_vec(),
                    },
                    checksum: 0,
                },
                false,
                true,
            )
            .unwrap();
        let info = route.browser_info().unwrap();
        assert_eq!(info[2], encode(&route.map, b"Custom scenario").unwrap());
        assert_eq!(info[4], encode(&route.map, b"Custom description").unwrap());
    }
    #[test]
    fn browser_counts_occupied_and_nonclosed_rows_separately_from_join_admission() {
        use RowKind::{Ai, Closed, Human, Open};
        use openmt2001::network::{Frame, Message, Row, codec, lobby::Slot};

        for (kinds, displayed, admission, joinable) in [
            (
                [Human, Ai, Open, Open, Closed, Closed],
                b"2/4",
                (1, 3),
                true,
            ),
            (
                [Human, Ai, Human, Ai, Closed, Closed],
                b"4/4",
                (2, 2),
                false,
            ),
            (
                [Human, Closed, Closed, Closed, Closed, Closed],
                b"1/1",
                (1, 1),
                false,
            ),
            ([Human; 6], b"6/6", (6, 6), false),
        ] {
            let mut selection = probe_selection(b"default", 2310);
            selection.snapshot.rows = std::array::from_fn(|i| {
                let kind = kinds[i];
                let occupied = matches!(kind, Human | Ai);
                Slot {
                    player: Row {
                        kind,
                        token: if occupied { i as i8 } else { -1 },
                        ready: occupied,
                        name: if occupied {
                            format!("Player {i}").into_bytes()
                        } else {
                            vec![]
                        },
                    },
                    peer: (kind == Human).then_some(i as u8),
                    difficulty: 0,
                }
            });
            // Both discovery and explicit-address probes receive this codec's snapshot.
            let bytes = codec::encode(&Frame {
                session: selection.session,
                sequence: 0,
                message: Message::Lobby(selection.snapshot),
            })
            .unwrap();
            // A nonsensical advertised row is rejected before presentation.
            // The final byte is the sixth row's difficulty, bounded to 0..=2.
            let mut invalid = bytes.clone();
            *invalid.last_mut().unwrap() = u8::MAX;
            assert!(codec::decode(&invalid).is_err());
            let Message::Lobby(snapshot) = codec::decode(&bytes).unwrap().message else {
                panic!("expected lobby advertisement")
            };
            selection.snapshot = snapshot;
            assert_eq!(selection.snapshot.capacity(), admission);
            for direct in [false, true] {
                let mut route = test_route();
                route.browser.address = selection.address.to_string();
                if direct {
                    route.probed(selection.clone());
                } else {
                    route.browser.discovered(vec![selection.clone()]);
                }
                route.browser.selected = Some(0);
                assert_eq!(
                    route.browser_info().unwrap()[1],
                    encode(&route.map, displayed).unwrap()
                );
                assert_eq!(route.browser.selection().is_some(), joinable);
            }
        }
    }
    #[test]
    fn map_notices_prefer_the_copys_line_over_the_engines() {
        let mut route = test_route();
        let own = openmt2001::engine_wording::map_transfer_notices();
        for (status, line) in [
            (MapStatus::AuthorityMissing, &own.missing),
            (MapStatus::WriteFailed, &own.write_failed),
        ] {
            route.map_notice(status);
            assert_eq!(route.notice.as_deref().map(str::as_bytes), Some(&line[..]));
        }
        route.map_notices = MapTransferNotices {
            downloading: b"fetching".to_vec(),
            overwrite: b"replace?".to_vec(),
            missing: b"no such\nmap".to_vec(),
            write_failed: b"not written".to_vec(),
        };
        route.map_notice(MapStatus::AuthorityMissing);
        assert_eq!(route.notice.as_deref(), Some("no such map"));
        route.map_notice(MapStatus::WriteFailed);
        assert_eq!(route.notice.as_deref(), Some("not written"));
    }
    #[test]
    fn engine_failures_return_to_browser_without_drawing_an_english_notice() {
        let mut route = test_route();
        route.visible = false;
        route.page = Page::Waiting;
        route.notice = Some("old map notice".into());
        route.map_prompt = Some(MapStatus::Downloading);
        route.finish(Some("synthetic engine failure".into()));
        assert!(route.page == Page::Browser);
        assert!(route.visible);
        assert!(route.notice.is_none());
        assert!(route.map_prompt.is_none());
        assert!(route.browser.results.is_empty());
        assert!(route.title(999999).unwrap().is_empty());
        assert!(route.notices.is_empty());
    }
    #[test]
    fn a_start_that_fails_on_differing_game_content_says_so_on_either_side() {
        for error in [
            "Connected startup version/content digest mismatch",
            "A peer could not validate connected startup content.",
        ] {
            let mut route = test_route();
            route.page = Page::Waiting;
            route.finish(Some(error.into()));
            assert!(route.page == Page::Browser);
            assert_eq!(
                route.notices,
                vec![(
                    openmt2001::engine_wording::VERSION_MISMATCH_TITLE,
                    openmt2001::engine_wording::game_content_differs_notice()
                )]
            );
        }
    }
    #[test]
    fn an_unreachable_address_returns_to_the_browser_with_a_notice() {
        let text = openmt2001::engine_wording::unreachable_notice(
            "192.0.2.7:2310".parse().unwrap(),
            openmt2001::engine_wording::Unreachable::NoAnswer,
            3,
        );
        let mut route = test_route();
        route.visible = false;
        route.page = Page::Waiting;
        route.apply_update(Update::Unreachable(text.clone()));
        assert!(route.page == Page::Browser && route.visible);
        assert_eq!(
            route.notices,
            vec![(openmt2001::engine_wording::UNREACHABLE_TITLE, text)]
        );
    }
    #[test]
    fn a_version_refusal_sends_a_joiner_back_to_the_browser_and_keeps_a_host_in_its_lobby() {
        let text =
            openmt2001::engine_wording::version_mismatch_for_guest(Release::V1_4, Release::V1_3);
        let mut joiner = test_route();
        joiner.page = Page::Waiting;
        joiner.join_prompt = Some(JoinPrompt::Connecting);
        joiner.apply_update(Update::Refused(text.clone()));
        assert!(joiner.page == Page::Browser && joiner.visible);
        // Only the notice speaks: not the generic could-not-connect prompt.
        assert!(joiner.join_prompt.is_none());
        assert_eq!(
            joiner.notices,
            vec![(openmt2001::engine_wording::VERSION_MISMATCH_TITLE, text)]
        );

        let mut host = test_route();
        host.page = Page::Lobby;
        host.view = Some(View {
            snapshot: probe_selection(b"default", 2310).snapshot,
            local_peer: 0,
            host: true,
            address: "127.0.0.1:2310".parse().unwrap(),
        });
        let told =
            openmt2001::engine_wording::version_mismatch_for_host(Release::V1_4, Release::V1_3);
        host.apply_update(Update::Refused(told.clone()));
        assert!(host.page == Page::Lobby && host.view.is_some());
        assert_eq!(host.notices.len(), 1);
        assert_eq!(host.notices[0].1, told);
    }
    #[test]
    fn join_requires_a_selected_probe_for_the_current_address_and_capacity() {
        let snapshot = Snapshot::host(
            Settings {
                name: b"Real session".to_vec(),
                level: 300001,
                parameter_bits: 2f32.to_bits(),
                difficulty: 0,
                map: b"default".to_vec(),
                map_checksum: 0,
                release: openmt2001::executable::release::Release::V1_4,
            },
            b"Host".to_vec(),
            0,
        )
        .unwrap();
        let mut b = Browser {
            address: "127.0.0.1:2310".into(),
            ..Default::default()
        };
        assert!(b.selection().is_none());
        b.results.push(Selection {
            address: b.address.parse().unwrap(),
            session: [1; 16],
            snapshot,
        });
        assert!(b.selection().is_none());
        b.selected = Some(0);
        assert!(b.selection().is_some());
        b.address = "127.0.0.1:2311".into();
        assert!(b.selection().is_none());
        b.invalidate();
        assert!(b.results.is_empty());
        assert!(b.selected.is_none());
    }
    #[test]
    fn lobby_chat_limits_each_character_by_width_and_bytes() {
        let tab = crate::ui::synthetic_text_font(11, 12);
        let map = (0..95).collect::<Vec<_>>();
        let measure = |text: &[u8]| crate::ui::text_width(&tab, &encode(&map, text)?, 1.);
        let mut input = vec![];
        type_chat_text(&mut input, &"w".repeat(45), measure);
        assert_eq!(input, vec![b'w'; 25]);
        assert_eq!(measure(&input).unwrap(), 250, "equality is admitted");
        let mut typed = vec![];
        for _ in 0..45 {
            type_chat_text(&mut typed, "w", measure);
        }
        assert_eq!(input, typed, "multi-character events obey the same limits");

        let narrow = crate::ui::synthetic_text_font(2, 12);
        input.clear();
        type_chat_text(&mut input, &"i".repeat(80), |text| {
            crate::ui::text_width(&narrow, &encode(&map, text)?, 1.)
        });
        assert_eq!(input, vec![b'i'; 50], "the byte cap still applies");
    }

    #[test]
    fn mode3_browser_and_map_popup_cue_admission() {
        let mut route = test_route();
        route.browser_panel = BrowserPanel::input_fixture();
        let center = |b: [f32; 4]| [(b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5];
        for id in [0, 5] {
            let p = center(route.browser_panel.control_bounds(id));
            assert_eq!(route.click_target(p), Some(id));
            route.mouse(Some(p), true);
            route.mouse(None, false); // armed release off must not change pages
            assert!(route.visible && route.page == Page::Browser);
        }
        route.browser.join_only = true;
        assert_eq!(
            route.click_target(center(route.browser_panel.control_bounds(0))),
            None
        );
        route.page = Page::Waiting;
        for status in [MapStatus::Overwrite, MapStatus::Downloading] {
            route.map_prompt = Some(status);
            for (id, b, _, _) in route.waiting_controls() {
                assert_eq!(route.click_target(center(b)), Some(id));
            }
        }
    }

    #[test]
    fn network_setup_wrapper_applies_held_edits_before_release() {
        let mut route = test_route();
        let (mut panel, state) = setup::held_fixture();
        panel.network_mode();
        route.setup_panel = panel;
        route.setup = Some(state);
        route.page = Page::Setup;
        route.mouse(Some([320., 70.]), true);
        route.text("X");
        route.mouse(None, false);
        route.mouse(Some([348., 108.]), true);
        route.mouse(None, false);
        route.mouse(Some([350., 150.]), true);
        for _ in 0..11 {
            route.service_held();
        }
        route.mouse(None, false);
        let setup::Outcome::Roster(h) = route.setup.as_mut().unwrap().confirm() else {
            panic!("setup")
        };
        assert_eq!(
            (h.session_name, h.difficulty, h.objective_target),
            (b"PlayerX".to_vec(), 1, 1200.)
        );
    }

    #[test]
    fn browser_held_capture_keeps_arrow_direction_and_delays_track_ownership() {
        let mut r = test_route();
        r.browser_panel = BrowserPanel::input_fixture();
        r.catalog = setup::held_fixture().1.catalog;
        r.browser.results = (0..40).map(|i| probe_selection(b"map", 2300 + i)).collect();
        r.browser.selected = Some(0);
        let center = |b: [f32; 4]| [(b[0] + b[2]) / 2., (b[1] + b[3]) / 2.];
        let pause = openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS;
        for description in [false, true] {
            let bar = r.browser_panel.slider(description).unwrap();
            let arrows = crate::ui::slider_arrows(bar, true);
            let first = |r: &Route| {
                if description {
                    r.browser.scroll.description_first
                } else {
                    r.browser.scroll.first
                }
            };
            let start = first(&r);
            r.mouse(Some(center(arrows[1])), true);
            assert_eq!(first(&r), start + 1);
            r.pointer([-20.; 2]);
            for _ in 0..pause + 2 {
                r.service_held();
            }
            assert_eq!(first(&r), start + 1);
            r.pointer(center(arrows[0]));
            r.service_held();
            assert_eq!(
                first(&r),
                start + 2,
                "captured direction survives opposite arrow"
            );
            r.pointer([30., 70.]);
            r.service_held();
            assert_eq!(
                r.browser.selected,
                Some(0),
                "captured arrow cannot select a row"
            );
            r.mouse(None, false);
            let track = center(crate::ui::slider_track(bar, true));
            let start = first(&r);
            r.mouse(Some(track), true);
            assert_eq!(first(&r), start, "press leaves track uncaptured");
            r.pointer([-20.; 2]);
            r.service_held();
            assert_eq!(first(&r), start, "first held sample can leave track");
            r.mouse(None, false);
            r.mouse(Some(track), true);
            r.service_held();
            r.pointer([700., 700.]);
            r.service_held();
            let bottom = first(&r);
            assert!(bottom > start);
            r.pointer([700., -100.]);
            r.mouse(Some([700., -100.]), false);
            r.service_held();
            assert_eq!(first(&r), bottom, "release does not sample track");
        }
    }

    #[test]
    fn browser_held_rows_latch_blank_space_and_arrows_repeat_without_release_edits() {
        let mut r = test_route();
        r.browser_panel = BrowserPanel::input_fixture();
        r.catalog = setup::held_fixture().1.catalog;
        r.browser.results = (0..2).map(|i| probe_selection(b"map", 2300 + i)).collect();
        r.mouse(Some([30., 58.]), true);
        assert_eq!(r.browser.selected, None, "press is not a held service");
        r.pointer([30., 70.]);
        r.mouse(None, false);
        assert_eq!(r.browser.selected, None, "click between services is inert");
        r.busy = true;
        r.mouse(Some([30., 70.]), true);
        r.busy = false;
        r.service_held();
        assert_eq!(r.browser.selected, Some(1), "first admitted held pass");
        r.mouse(None, false);
        r.mouse(Some([30., 58.]), true);
        assert_eq!(r.browser.selected, Some(1));
        r.service_held();
        assert_eq!(r.browser.selected, Some(0));
        r.pointer([30., 70.]);
        r.service_held();
        assert_eq!(r.browser.selected, Some(0));
        r.mouse(None, false);
        assert_eq!(r.browser.selected, Some(0));
        r.mouse(Some([30., 160.]), true);
        r.service_held(); // blank space consumes the first phase-5 pass
        r.pointer([30., 70.]);
        r.service_held();
        assert_eq!(r.browser.selected, Some(0), "blank first pass latches");
        r.pointer([-1.; 2]);
        r.pointer([30., 70.]);
        assert_eq!(r.browser.selected, Some(0));
        r.service_held();
        assert_eq!(
            r.browser.selected,
            Some(0),
            "physical leave cannot rearm captured list"
        );
        r.mouse(None, false);
        r.browser.results = (0..32).map(|i| probe_selection(b"map", 2300 + i)).collect();
        for description in [false, true] {
            let b = crate::ui::slider_arrows(r.browser_panel.slider(description).unwrap(), true)[1];
            let p = [(b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5];
            let first = |r: &Route| {
                if description {
                    r.browser.scroll.description_first
                } else {
                    r.browser.scroll.first
                }
            };
            let before = first(&r);
            r.mouse(Some(p), true);
            assert_eq!(first(&r), before + 1);
            assert!(r.click_target(p).is_some());
            for _ in 1..=10 {
                r.service_held();
            }
            assert_eq!(first(&r), before + 1);
            r.service_held();
            assert_eq!(first(&r), before + 2);
            r.mouse(None, false);
            assert_eq!(first(&r), before + 2);
        }
    }

    #[test]
    fn peer_browser_metadata_is_mapped_without_unwinding_the_route() {
        use crate::ui::peer_text_test as peer;
        let mut route = test_route();
        for map in [peer::alphabet(), (0..95).collect()] {
            route.map = map;
            for text in peer::cases() {
                for field in [0, 1] {
                    if let Some(snapshot) = peer::received_snapshot(&text, field) {
                        route.browser.results = vec![Selection {
                            address: "127.0.0.1:1".parse().unwrap(),
                            session: [7; 16],
                            snapshot,
                        }];
                        route.browser.selected = Some(0);
                        assert_eq!(route.browser_rows().unwrap().len(), 1);
                        route.browser_info().unwrap();
                        assert!(route.page == Page::Browser);
                    }
                }
            }
        }
    }

    pub(super) fn test_route() -> Route {
        // Only the setup options need a PE here; seven empty synthetic rows
        // keep this chat/worker integration test independent of original files.
        let mut exe = vec![0u8; 0x200 + 7 * 24];
        exe[..2].copy_from_slice(b"MZ");
        exe[0x3c..0x40].copy_from_slice(&0x40u32.to_le_bytes());
        exe[0x40..0x44].copy_from_slice(b"PE\0\0");
        exe[0x44..0x46].copy_from_slice(&0x14cu16.to_le_bytes());
        exe[0x46..0x48].copy_from_slice(&1u16.to_le_bytes());
        exe[0x54..0x56].copy_from_slice(&32u16.to_le_bytes());
        exe[0x58..0x5a].copy_from_slice(&0x10bu16.to_le_bytes());
        exe[0x74..0x78].copy_from_slice(&0x0040_0000u32.to_le_bytes());
        exe[0x88..0x8c].copy_from_slice(&(7u32 * 24).to_le_bytes());
        exe[0x8c..0x90].copy_from_slice(&0x200u32.to_le_bytes());
        let options =
            openmt2001::skirmish::Options::from_rules(vec![Default::default(); 7]).unwrap();
        Route {
            request: None,
            busy: false,
            cancellation: None,
            visible: true,
            notice: None,
            notices: Vec::new(),
            user_notices: Vec::new(),
            release: Release::V1_4,
            page: Page::Browser,
            // Prevent unit tests from spawning real UDP :2311 discovery broadcasts.
            browser: Browser {
                discovery_started: true,
                ..Browser::default()
            },
            browser_input: BrowserInput::default(),
            launch: Options::default(),
            setup: None,
            setup_input: setup::Input::default(),
            setup_panel: setup::SetupPanel::inert(options),
            roster_panel: roster::RosterPanel::inert(vec![vec![255]; 1800]),
            worker: None,
            view: None,
            lobby_objective: None,
            catalog: Catalog::default(),
            scripts: PathBuf::new(),
            executable: exe.clone(),
            map_notices: openmt2001::engine_wording::map_transfer_notices(),
            strings: vec![vec![]; 2300],
            map: (0..95).collect(),
            token_names: std::array::from_fn(|i| vec![b'A' + i as u8]),
            name: b"Host".to_vec(),
            save_root: PathBuf::new(),
            token: 1,
            press: None,
            browser_panel: BrowserPanel::inert(),
            chat_input: vec![],
            name_input: None,
            name_submitted: false,
            lobby_focus: LobbyFocus::Chat,
            map_prompt: None,
            join_prompt: None,
            join_modal: Default::default(),
            join_button: [0.; 4],
            reconnect_credentials: None,
        }
    }
    pub(super) fn host_route() -> Route {
        let mut route = test_route();
        route.worker = Some(
            Handle::open_isolated(
                Open::Host {
                    address: "127.0.0.1:0".parse().unwrap(),
                    snapshot: Snapshot::host(
                        Settings {
                            name: b"Game".to_vec(),
                            level: 300001,
                            parameter_bits: 2f32.to_bits(),
                            difficulty: 0,
                            map: b"default".to_vec(),
                            map_checksum: 0,
                            release: openmt2001::executable::release::Release::V1_4,
                        },
                        b"Host".to_vec(),
                        1,
                    )
                    .unwrap(),
                    token_names: route.token_names.clone(),
                },
                None,
            )
            .unwrap(),
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while route.page != Page::Lobby {
            assert!(std::time::Instant::now() < deadline, "lobby not opened");
            route.poll();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        route
    }
    pub(super) fn poll_lobby_until(route: &mut Route, ready: impl Fn(&View) -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            route.poll();
            if route.view.as_ref().is_some_and(&ready) {
                return;
            }
            assert!(std::time::Instant::now() < deadline, "lobby update missing");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    #[test]
    fn browser_lists_discovered_row_without_a_typed_address() {
        use std::{
            net::Ipv4Addr,
            time::{Duration, Instant},
        };
        let responder = discovery::Responder::bind((Ipv4Addr::LOCALHOST, 0).into()).unwrap();
        let target = responder.local_addr().unwrap();
        let host = Handle::open_isolated_with_discovery(
            Open::Host {
                address: (Ipv4Addr::LOCALHOST, 0).into(),
                snapshot: probe_selection(b"default", 0).snapshot,
                token_names: std::array::from_fn(|i| vec![b'A' + i as u8]),
            },
            responder,
        )
        .unwrap();
        let mut route = test_route();
        route.browser.discovery = Some(
            discovery::Browser::with_targets(vec![target], Duration::from_millis(50)).unwrap(),
        );
        route.browser.discovery_started = true;
        let deadline = Instant::now() + Duration::from_secs(10);
        while route.browser.results.is_empty() {
            assert!(Instant::now() < deadline, "discovered session row missing");
            route.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(route.browser.address.is_empty());
        assert!(route.worker.is_none());
        assert_eq!(
            route.browser_rows().unwrap(),
            vec![encode(&route.map, b"Test session (v1.40)").unwrap()]
        );
        route
            .activate_inner(Some(Target::BrowserRow(0)), None)
            .unwrap();
        assert!(route.browser.selection().is_some());
        route.browser.scroll.first = 10;
        drop(host);
        while !route.browser.results.is_empty() {
            assert!(Instant::now() < deadline, "closed session row remained");
            route.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(route.browser.selection().is_none());
        assert_eq!(route.browser.scroll.first, 0);
        route.back();
        assert!(route.browser.discovery.is_none());
    }
    #[test]
    fn discovery_expiry_preserves_direct_sessions_order_and_selection() {
        let mut route = test_route();
        let first = probe_selection(b"default", 2310);
        let direct = probe_selection(b"default", 2311);
        let third = probe_selection(b"default", 2312);
        route.browser.discovered(vec![first.clone()]);
        route.probed(direct.clone());
        route.browser.discovered(vec![first.clone(), third.clone()]);
        assert_eq!(
            route.browser.results,
            vec![first.clone(), direct.clone(), third.clone()]
        );
        route
            .activate_inner(Some(Target::BrowserRow(1)), None)
            .unwrap();
        route.browser.discovered(vec![third.clone()]);
        assert_eq!(route.browser.results, vec![direct.clone(), third]);
        assert_eq!(route.browser.selected, Some(0));
        assert_eq!(route.browser.selection(), Some(&direct));
        route.browser.discovered(vec![]);
        assert_eq!(route.browser.results, vec![direct]);

        route.browser.invalidate();
        route.browser.discovered(
            (0..20)
                .map(|i| probe_selection(b"default", 3000 + i))
                .collect(),
        );
        assert_eq!(route.browser.results.len(), discovery::MAX_SESSIONS);
        let direct = probe_selection(b"default", 4000);
        route.probed(direct.clone());
        assert_eq!(route.browser.results.len(), discovery::MAX_SESSIONS);
        route.browser.discovered(vec![]);
        assert_eq!(route.browser.results, vec![direct]);
    }
    #[test]
    fn session_aliases_share_one_row_and_direct_ip_retention() {
        let first = probe_selection(b"default", 2310);
        let mut alias = first.clone();
        alias.address = (std::net::Ipv4Addr::new(192, 168, 1, 2), 2310).into();
        for direct_first in [false, true] {
            let mut route = test_route();
            if direct_first {
                route.probed(first.clone());
                route.browser.discovered(vec![alias.clone()]);
            } else {
                route.browser.discovered(vec![first.clone(), alias.clone()]);
                assert_eq!(route.browser.results, vec![first.clone()]);
                route.probed(alias.clone());
            }
            assert_eq!(route.browser.results, vec![first.clone()]);
            route
                .activate_inner(Some(Target::BrowserRow(0)), None)
                .unwrap();
            let mut updated = alias.clone();
            updated.snapshot.settings.name = b"Updated session".to_vec();
            route.browser.discovered(vec![updated]);
            assert_eq!(route.browser.results.len(), 1);
            assert_eq!(route.browser.results[0].address, first.address);
            assert_eq!(route.browser.selected, Some(0));
            assert_eq!(
                route.browser.selection().unwrap().snapshot.settings.name,
                b"Updated session"
            );
            route.browser.discovered(vec![]);
            assert_eq!(route.browser.results.len(), 1);
            assert_eq!(route.browser.results[0].session, first.session);
            assert!(route.browser.selection().is_some());
            route.probed(alias.clone());
            assert_eq!(route.browser.direct, vec![first.session]);
            assert_eq!(route.browser.results, vec![first.clone()]);
        }
    }
    #[test]
    fn ai_name_labels_are_inert_while_slot_types_and_character_arrows_work() {
        let mut route = host_route();
        route.roster_panel.test_lobby_controls();
        let click = |route: &mut Route, bounds: [f32; 4]| {
            let point = [(bounds[0] + bounds[2]) / 2., (bounds[1] + bounds[3]) / 2.];
            route.mouse(Some(point), true);
            route.mouse(Some(point), false);
        };
        for row in 1..6 {
            let selector = route.roster_panel.action_bounds(12 + row).unwrap();
            click(&mut route, selector);
            poll_lobby_until(&mut route, |v| {
                v.snapshot.rows[row].player.kind == RowKind::Ai
            });
            let before = route.view.as_ref().unwrap().snapshot.clone();
            let slot = &before.rows[row];
            assert!(slot.player.ready);
            assert_eq!(
                slot.player.token, 0,
                "first token is free again for each row"
            );
            assert_eq!(slot.player.name, route.token_names[0]);

            let label = route.roster_panel.name_bounds(row).unwrap();
            let point = [(label[0] + label[2]) / 2., (label[1] + label[3]) / 2.];
            assert!(route.target(point).is_none());
            assert!(route.click_target(point).is_none());
            click(&mut route, label);
            route.text("Label trial");
            route.commit_text();
            assert!(!route.is_editing());
            assert!(route.name_input.is_none());
            assert!(route.chat_input.is_empty());

            let arrow = route.roster_panel.action_bounds(2 * row + 1).unwrap();
            click(&mut route, arrow);
            poll_lobby_until(&mut route, |v| {
                v.snapshot.rows[row].player.token != slot.player.token
            });
            let after = &route.view.as_ref().unwrap().snapshot;
            assert_eq!(
                after.revision,
                before.revision + 1,
                "only the arrow edits the row"
            );
            assert_eq!(after.rows[row].difficulty, slot.difficulty);
            assert_eq!(
                after.rows[row].player.name,
                route.token_names[after.rows[row].player.token as usize]
            );
            assert!(after.rows[row].player.ready);

            for kind in [RowKind::Closed, RowKind::Open] {
                click(&mut route, selector);
                poll_lobby_until(&mut route, |v| v.snapshot.rows[row].player.kind == kind);
                let slot = &route.view.as_ref().unwrap().snapshot.rows[row];
                assert_eq!(slot.player.token, -1);
                assert!(!slot.player.ready);
                assert!(slot.player.name.is_empty());
                assert_eq!(slot.difficulty, before.rows[row].difficulty);
            }
        }
        assert!(
            route
                .worker
                .as_ref()
                .unwrap()
                .chat_view()
                .unwrap()
                .lines
                .is_empty()
        );
        route.back();
    }
    #[test]
    fn ready_host_keeps_character_arrows_and_cannot_stay_unticked() {
        let mut route = host_route();
        let original = route.view.as_ref().unwrap().snapshot.rows[0].player.token;
        assert!(route.view.as_ref().unwrap().snapshot.rows[0].player.ready);
        let revision = route.view.as_ref().unwrap().snapshot.revision;
        route.activate_inner(Some(Target::Lobby(18)), None).unwrap();
        poll_lobby_until(&mut route, |v| v.snapshot.revision > revision);
        assert!(route.view.as_ref().unwrap().snapshot.rows[0].player.ready);
        for (id, token) in [(1, (original + 1) % 10), (0, original)] {
            assert!(route.enabled(id));
            route.activate_inner(Some(Target::Lobby(id)), None).unwrap();
            poll_lobby_until(&mut route, |v| v.snapshot.rows[0].player.token == token);
            assert!(route.view.as_ref().unwrap().snapshot.rows[0].player.ready);
        }
        route.back();
    }
    #[test]
    fn ready_client_character_arrows_unlock_after_unticking() {
        let mut host = host_route();
        let probe =
            Handle::open_isolated(Open::Probe(host.view.as_ref().unwrap().address), None).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let selection = loop {
            match probe.poll() {
                Some(Update::Probed(selection)) => break selection,
                Some(Update::Failed(error)) => panic!("{error}"),
                _ => (),
            }
            assert!(std::time::Instant::now() < deadline, "probe did not finish");
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        drop(probe);
        let mut client = test_route();
        client.worker = Some(
            Handle::open_isolated(
                Open::Join {
                    selection,
                    name: b"Guest".to_vec(),
                    token: 2,
                    release: openmt2001::executable::release::Release::V1_4,
                },
                None,
            )
            .unwrap(),
        );
        poll_lobby_until(&mut client, |_| true);
        let view = client.view.as_ref().unwrap();
        assert!(!view.host);
        let row = view.snapshot.local_row(view.local_peer).unwrap();
        let original = view.snapshot.rows[row].player.token;
        for ready in [true, false] {
            client
                .activate_inner(Some(Target::Lobby(18 + row)), None)
                .unwrap();
            poll_lobby_until(&mut client, |v| v.snapshot.rows[row].player.ready == ready);
            for id in [2 * row, 2 * row + 1] {
                assert_eq!(client.enabled(id), !ready);
                if ready {
                    client
                        .activate_inner(Some(Target::Lobby(id)), None)
                        .unwrap();
                }
            }
        }
        assert_eq!(
            client.view.as_ref().unwrap().snapshot.rows[row]
                .player
                .token,
            original
        );
        let id = 2 * row + 1;
        let revision = client.view.as_ref().unwrap().snapshot.revision;
        client
            .activate_inner(Some(Target::Lobby(id)), None)
            .unwrap();
        // Ready is local immediately, so its older acknowledgements can still
        // precede this character result. Wait for the requested field itself.
        poll_lobby_until(&mut client, |v| {
            v.snapshot.revision > revision && v.snapshot.rows[row].player.token != original
        });
        assert_ne!(
            client.view.as_ref().unwrap().snapshot.rows[row]
                .player
                .token,
            original
        );
        client.back();
        host.back();
    }
    #[test]
    fn roster_refresh_preserves_held_character_and_ready_clicks() {
        let mut host = host_route();
        host.roster_panel.test_lobby_controls();
        let probe =
            Handle::open_isolated(Open::Probe(host.view.as_ref().unwrap().address), None).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let selection = loop {
            match probe.poll() {
                Some(Update::Probed(selection)) => break selection,
                Some(Update::Failed(error)) => panic!("{error}"),
                _ => (),
            }
            assert!(std::time::Instant::now() < deadline, "probe did not finish");
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        drop(probe);
        let mut client = test_route();
        client.roster_panel.test_lobby_controls();
        client.worker = Some(
            Handle::open_isolated(
                Open::Join {
                    selection,
                    name: b"Guest".to_vec(),
                    token: 2,
                    release: openmt2001::executable::release::Release::V1_4,
                },
                None,
            )
            .unwrap(),
        );
        poll_lobby_until(&mut client, |_| true);
        poll_lobby_until(&mut host, |v| v.snapshot.rows[1].peer.is_some());
        let point = |route: &Route, id| {
            let [l, t, r, b] = route.roster_panel.action_bounds(id).unwrap();
            [(l + r) / 2., (t + b) / 2.]
        };

        // A peer's Ready publication can arrive between mouse down and up.
        let arrow = point(&host, 1);
        host.mouse(Some(arrow), true);
        client
            .activate_inner(Some(Target::Lobby(19)), None)
            .unwrap();
        poll_lobby_until(&mut host, |v| v.snapshot.rows[1].player.ready);
        assert!(matches!(host.press, Some(Target::Lobby(1))));
        host.mouse(Some(arrow), false);
        poll_lobby_until(&mut host, |v| v.snapshot.rows[0].player.token == 3);
        poll_lobby_until(&mut client, |v| v.snapshot.rows[0].player.token == 3);

        client
            .activate_inner(Some(Target::Lobby(19)), None)
            .unwrap();
        poll_lobby_until(&mut host, |v| !v.snapshot.rows[1].player.ready);
        let revision = host.view.as_ref().unwrap().snapshot.revision;
        poll_lobby_until(&mut client, |v| v.snapshot.revision >= revision);
        let arrow = point(&client, 3);
        client.mouse(Some(arrow), true);
        host.activate_inner(Some(Target::Lobby(18)), None).unwrap();
        poll_lobby_until(&mut client, |v| v.snapshot.revision > revision);
        assert!(matches!(client.press, Some(Target::Lobby(3))));
        client.mouse(Some(arrow), false);
        poll_lobby_until(&mut host, |v| v.snapshot.rows[1].player.token == 4);
        poll_lobby_until(&mut client, |v| v.snapshot.rows[1].player.token == 4);

        // Ready is another release-activated control on the same route.
        let ready = point(&client, 19);
        client.mouse(Some(ready), true);
        host.activate_inner(Some(Target::Lobby(1)), None).unwrap();
        poll_lobby_until(&mut client, |v| v.snapshot.rows[0].player.token == 5);
        assert!(matches!(client.press, Some(Target::Lobby(19))));
        client.mouse(Some(ready), false);
        poll_lobby_until(&mut host, |v| v.snapshot.rows[1].player.ready);
        assert!(client.view.as_ref().unwrap().snapshot.rows[1].player.ready);

        // Explicit focus cancellation must still retire a pending click.
        client.mouse(Some(ready), true);
        client.cancel_input();
        client.mouse(Some(ready), false);
        assert!(client.view.as_ref().unwrap().snapshot.rows[1].player.ready);
        client.back();
        host.back();
    }

    #[test]
    fn rapid_ready_clicks_update_arrow_gating_before_acknowledgement() {
        let mut host = host_route();
        let probe =
            Handle::open_isolated(Open::Probe(host.view.as_ref().unwrap().address), None).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let selection = loop {
            match probe.poll() {
                Some(Update::Probed(selection)) => break selection,
                Some(Update::Failed(error)) => panic!("{error}"),
                _ => (),
            }
            assert!(std::time::Instant::now() < deadline, "probe did not finish");
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        drop(probe);
        let mut client = test_route();
        client.worker = Some(
            Handle::open_isolated(
                Open::Join {
                    selection,
                    name: b"Guest".to_vec(),
                    token: 2,
                    release: openmt2001::executable::release::Release::V1_4,
                },
                None,
            )
            .unwrap(),
        );
        poll_lobby_until(&mut client, |_| true);
        let initial = client.view.as_ref().unwrap();
        let revision = initial.snapshot.revision;
        let row = initial.snapshot.local_row(initial.local_peer).unwrap();
        let token = initial.snapshot.rows[row].player.token;
        client
            .activate_inner(Some(Target::Lobby(18 + row)), None)
            .unwrap();
        assert!(
            client.view.as_ref().unwrap().snapshot.rows[row]
                .player
                .ready
        );
        assert!(!client.enabled(2 * row + 1));
        // Ready gates both input and drawing immediately, even before poll.
        client
            .activate_inner(Some(Target::Lobby(2 * row + 1)), None)
            .unwrap();
        poll_lobby_until(&mut host, |v| v.snapshot.revision > revision);
        assert!(host.view.as_ref().unwrap().snapshot.rows[row].player.ready);
        client
            .activate_inner(Some(Target::Lobby(18 + row)), None)
            .unwrap();
        assert!(
            !client.view.as_ref().unwrap().snapshot.rows[row]
                .player
                .ready
        );
        assert!(client.enabled(2 * row + 1));
        // The queued first acknowledgement cannot undo the second click.
        client.poll();
        assert!(
            !client.view.as_ref().unwrap().snapshot.rows[row]
                .player
                .ready
        );
        assert!(client.enabled(2 * row + 1));
        poll_lobby_until(&mut host, |v| v.snapshot.revision >= revision + 2);
        poll_lobby_until(&mut client, |v| v.snapshot.revision >= revision + 2);
        assert!(!host.view.as_ref().unwrap().snapshot.rows[row].player.ready);
        assert_eq!(
            host.view.as_ref().unwrap().snapshot.rows[row].player.token,
            token
        );
        assert!(!client.enabled(0));
        client.back();
        host.back();
    }
    #[test]
    fn host_row_switch_returns_a_ready_or_unready_guest_silently_to_the_browser() {
        for ready in [false, true] {
            let mut host = host_route();
            let address = host.view.as_ref().unwrap().address;
            let probe = Handle::open_isolated(Open::Probe(address), None).unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            let selection = loop {
                match probe.poll() {
                    Some(Update::Probed(selection)) => break selection,
                    Some(Update::Failed(error)) => panic!("{error}"),
                    _ => (),
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(std::time::Duration::from_millis(5));
            };
            let mut client = test_route();
            client.worker = Some(
                Handle::open_isolated(
                    Open::Join {
                        selection,
                        name: b"Guest".to_vec(),
                        token: 2,
                        release: openmt2001::executable::release::Release::V1_4,
                    },
                    None,
                )
                .unwrap(),
            );
            poll_lobby_until(&mut client, |_| true);
            let view = client.view.as_ref().unwrap();
            let row = view.snapshot.local_row(view.local_peer).unwrap();
            if ready {
                client
                    .activate_inner(Some(Target::Lobby(18 + row)), None)
                    .unwrap();
                poll_lobby_until(&mut client, |v| v.snapshot.rows[row].player.ready);
            }
            poll_lobby_until(&mut host, |v| {
                v.snapshot.rows[row].peer.is_some() && v.snapshot.rows[row].player.ready == ready
            });
            assert!(!host.enabled(12));
            assert!(host.enabled(12 + row));
            assert!((12..=17).all(|id| !client.enabled(id)));
            client.chat_input = b"unsent".to_vec();
            host.activate_inner(Some(Target::Lobby(12 + row)), None)
                .unwrap();
            while client.page != Page::Browser {
                assert!(
                    std::time::Instant::now() < deadline,
                    "removed guest stayed in lobby"
                );
                client.poll();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(client.visible);
            assert!(client.worker.is_none());
            assert!(client.view.is_none());
            assert!(client.notice.is_none());
            assert!(client.join_prompt.is_none());
            assert!(client.request.is_none());
            assert!(client.cancellation.is_none());
            assert!(!client.busy);
            assert!(client.chat_input.is_empty());
            poll_lobby_until(&mut host, |v| {
                v.snapshot.rows[row].player.kind == RowKind::Ai
            });
            assert!(host.page == Page::Lobby);
            assert!(host.notice.is_none());
            client.back();
            host.back();
        }
    }

    #[test]
    fn own_name_press_routes_input_and_publishes_host_and_nonzero_guest() {
        let mut host = host_route();
        host.roster_panel.test_name_fields();
        // Occupy row 1 with an AI, so the guest's transport slot 1 owns row 2.
        host.worker
            .as_ref()
            .unwrap()
            .action(Action::Kind(1))
            .unwrap();
        poll_lobby_until(&mut host, |v| v.snapshot.rows[1].player.kind == RowKind::Ai);
        let probe =
            Handle::open_isolated(Open::Probe(host.view.as_ref().unwrap().address), None).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let selection = loop {
            match probe.poll() {
                Some(Update::Probed(selection)) => break selection,
                Some(Update::Failed(error)) => panic!("{error}"),
                _ => (),
            }
            assert!(std::time::Instant::now() < deadline, "probe did not finish");
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        drop(probe);
        let mut guest = test_route();
        guest.roster_panel.test_name_fields();
        guest.worker = Some(
            Handle::open_isolated(
                Open::Join {
                    selection,
                    name: b"Guest".to_vec(),
                    token: 3,
                    release: openmt2001::executable::release::Release::V1_4,
                },
                None,
            )
            .unwrap(),
        );
        poll_lobby_until(&mut guest, |_| true);
        let peer = guest.view.as_ref().unwrap().local_peer;
        assert_eq!(peer, 1);
        assert_eq!(
            guest.view.as_ref().unwrap().snapshot.local_row(peer),
            Some(2)
        );
        assert_ne!(usize::from(peer), 2);
        poll_lobby_until(&mut host, |v| v.snapshot.local_row(peer) == Some(2));
        let before = host.view.as_ref().unwrap().snapshot.clone();
        for (route, row, expected) in [
            (&mut host, 0, b"Host!".as_slice()),
            (&mut guest, 2, b"Guest!".as_slice()),
        ] {
            let point = [150., 110. + row as f32 * 30.];
            assert!(route.target(point) == Some(Target::Name));
            let remote = [150., 110. + (if row == 0 { 2 } else { 0 }) as f32 * 30.];
            assert!(route.target(remote) != Some(Target::Name));
            route.mouse(Some(point), true);
            assert!(route.name_input.is_some(), "focus on press, before release");
            route.text("x東京\n");
            route.erase();
            route.text("!");
            route.mouse(None, false);
            assert_eq!(route.name_input.as_deref(), Some(expected));
            assert!(route.chat_input.is_empty());
            route.commit_text();
            assert_eq!(route.name_input.as_deref(), Some(expected));
            poll_lobby_until(route, |v| v.snapshot.rows[row].player.name == expected);
            assert!(!route.is_editing());
            route.text("ignored");
            route.erase();
            route.commit_text();
            assert!(route.chat_input.is_empty(), "Return does not focus chat");
            // Empty Return publishes the empty row and prevents Start.
            route.mouse(Some(point), true);
            for _ in 0..expected.len() {
                route.erase();
            }
            route.commit_text();
            assert_eq!(route.name_input.as_deref(), Some(b"".as_slice()));
            poll_lobby_until(route, |v| v.snapshot.rows[row].player.name.is_empty());
            assert!(!route.view.as_ref().unwrap().snapshot.start_enabled());
            route.mouse(Some(point), true);
            route.text(std::str::from_utf8(expected).unwrap());
            route.commit_text();
            poll_lobby_until(route, |v| v.snapshot.rows[row].player.name == expected);
            // Blur retains the visible draft but neither Ready nor chat
            // submits it. A later focus/Return still submits that same draft.
            route.mouse(Some(point), true);
            route.text("?");
            let ready = [450., 110. + row as f32 * 30.];
            let revision = route.view.as_ref().unwrap().snapshot.revision;
            route.mouse(Some(ready), true);
            route.mouse(Some(ready), false);
            assert!(!route.is_editing());
            route
                .activate_inner(Some(Target::Lobby(18 + row)), None)
                .unwrap();
            poll_lobby_until(route, |v| v.snapshot.revision > revision);
            assert_eq!(
                route.view.as_ref().unwrap().snapshot.rows[row].player.name,
                expected
            );
            // Restore readiness after the blur check.
            let revision = route.view.as_ref().unwrap().snapshot.revision;
            route
                .activate_inner(Some(Target::Lobby(18 + row)), None)
                .unwrap();
            poll_lobby_until(route, |v| v.snapshot.revision > revision);
            let chat = [350., 310.];
            route.mouse(Some(chat), true);
            route.mouse(Some(chat), false);
            assert!(route.name_input.is_some());
            route.text("chat");
            assert_eq!(route.chat_input, b"chat");
            route.mouse(Some(point), true);
            assert_eq!(route.name_input.as_deref().unwrap().last(), Some(&b'?'));
            route.erase();
            route.commit_text();
            poll_lobby_until(route, |v| v.snapshot.rows[row].player.name == expected);
        }
        poll_lobby_until(&mut host, |v| v.snapshot.rows[2].player.name == b"Guest!");
        let final_view = host.view.as_ref().unwrap();
        for row in [1, 3, 4, 5] {
            assert_eq!(final_view.snapshot.rows[row], before.rows[row]);
        }
        for row in [0, 2] {
            assert_eq!(final_view.snapshot.rows[row].peer, before.rows[row].peer);
            assert_eq!(
                final_view.snapshot.rows[row].player.token,
                before.rows[row].player.token
            );
            assert_eq!(
                final_view.snapshot.rows[row].player.ready,
                before.rows[row].player.ready
            );
        }
        guest.back();
        host.back();
    }

    #[test]
    fn colliding_guest_join_and_rename_display_disambiguated_names() {
        let mut host = host_route();
        host.roster_panel.test_name_fields();
        let host_name = host.view.as_ref().unwrap().snapshot.rows[0]
            .player
            .name
            .clone();
        let probe =
            Handle::open_isolated(Open::Probe(host.view.as_ref().unwrap().address), None).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let selection = loop {
            match probe.poll() {
                Some(Update::Probed(selection)) => break selection,
                Some(Update::Failed(error)) => panic!("{error}"),
                _ => (),
            }
            assert!(std::time::Instant::now() < deadline, "probe did not finish");
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        drop(probe);
        // Guest joins with the host's exact name and receives " <name> 2".
        let mut guest = test_route();
        guest.roster_panel.test_name_fields();
        guest.worker = Some(
            Handle::open_isolated(
                Open::Join {
                    selection,
                    name: host_name.clone(),
                    token: 2,
                    release: openmt2001::executable::release::Release::V1_4,
                },
                None,
            )
            .unwrap(),
        );
        let mut expected = host_name.clone();
        expected.extend_from_slice(b" 2");
        poll_lobby_until(&mut guest, |v| v.snapshot.rows[1].player.name == expected);
        // Renaming to collide with the host clears name_input once the authority
        // publishes the numbered name.
        let point = [150., 140.];
        guest.mouse(Some(point), true);
        for _ in 0..expected.len() {
            guest.erase();
        }
        guest.text(std::str::from_utf8(&host_name).unwrap());
        guest.commit_text();
        assert_eq!(guest.name_input.as_deref(), Some(host_name.as_slice()));
        let revision = guest.view.as_ref().unwrap().snapshot.revision;
        poll_lobby_until(&mut guest, |v| v.snapshot.revision > revision);
        assert!(guest.name_input.is_none());
        assert_eq!(
            guest.view.as_ref().unwrap().snapshot.rows[1].player.name,
            expected
        );
        guest.back();
        host.back();
    }

    #[test]
    fn start_reads_the_visible_name_draft_after_blur() {
        let mut route = host_route();
        route.roster_panel.test_name_fields();
        route
            .worker
            .as_ref()
            .unwrap()
            .action(Action::Kind(1))
            .unwrap();
        poll_lobby_until(&mut route, |v| v.snapshot.start_enabled());
        let point = [150., 110.];
        route.mouse(Some(point), true);
        for _ in 0..4 {
            route.erase();
        }
        route.mouse(Some([500., 400.]), true);
        assert!(!route.is_editing());
        assert_eq!(route.name_input.as_deref(), Some(b"".as_slice()));
        assert!(route.start_available());
        route.activate_inner(Some(Target::Lobby(25)), None).unwrap();
        // A subsequent row edit exposes the value Start read locally, while
        // proving the refused Start did not prepare a game.
        route
            .worker
            .as_ref()
            .unwrap()
            .action(Action::Ready)
            .unwrap();
        poll_lobby_until(&mut route, |v| v.snapshot.rows[0].player.name.is_empty());
        assert!(route.request.is_none());
        assert!(route.name_input.is_none());
        assert_eq!(
            route.view.as_ref().unwrap().snapshot.rows[0].player.name,
            b""
        );
        route.mouse(Some(point), true);
        route.text("Draft");
        route.mouse(Some([500., 400.]), true);
        assert!(route.start_available());
        route.activate_inner(Some(Target::Lobby(25)), None).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while route.request.is_none() {
            route.poll();
            assert!(std::time::Instant::now() < deadline, "Start missing");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let Some(crate::intro::connected_start::Request::Fresh { ticket, .. }) =
            route.request.as_ref()
        else {
            panic!("expected fresh connected start request");
        };
        assert_eq!(ticket.view.snapshot.rows[0].player.name, b"Draft");
        route.back();
    }

    #[test]
    fn lobby_chat_input_holds_typed_text_and_enter_sends_one_echo() {
        let mut route = host_route();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        assert!(route.is_editing());
        route.text("hi there\u{7}");
        route.erase();
        route.text("e!");
        assert_eq!(route.chat_input, b"hi there!");
        route.commit_text();
        assert!(route.chat_input.is_empty());
        let chat = |route: &Route| route.worker.as_ref().and_then(Handle::chat_view).unwrap();
        while chat(&route).lines.is_empty() {
            assert!(std::time::Instant::now() < deadline, "chat echo missing");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // Empty Enter sends nothing; the one echo is named from the admitted row.
        route.commit_text();
        std::thread::sleep(std::time::Duration::from_millis(100));
        let lines = chat(&route).lines;
        assert_eq!(lines.len(), 1);
        assert_eq!(
            (lines[0].text.as_slice(), lines[0].token),
            (&b"Host: hi there!"[..], 1)
        );
        route.back();
        assert!(route.chat_input.is_empty());
    }
}

#[cfg(test)]
#[path = "multiplayer_join_tests.rs"]
mod join_tests;

#[cfg(test)]
impl Route {
    pub(super) fn routing_test_fixture() -> Self {
        let mut route = tests::test_route();
        route.visible = false;
        route
    }
}

#[cfg(test)]
mod held_routing_tests {
    use super::*;
    use crate::menu::{
        Menu,
        held_routing_tests::{center, one_button_sequence, sequence, silent},
    };

    #[test]
    fn button_origin_hold_cannot_select_browser_rows_or_edit_network_setup() {
        let scratch = tempfile::tempdir().unwrap();
        let mut menu = Menu::routing_test_fixture(scratch.path());
        let mut route = tests::test_route();
        route.browser_panel = BrowserPanel::input_fixture();
        route.catalog = setup::held_fixture().1.catalog;
        route.browser.results = (0..40)
            .map(|i| tests::probe_selection(b"invented.lua", 2300 + i))
            .collect();
        route.browser.selected = Some(0);
        menu.multiplayer = route;
        let button = center(menu.multiplayer.browser_panel.control_bounds(0));
        menu.pointer(button);
        menu.mouse_button(true);
        menu.pointer([30., 70.]);
        menu.desktop_ui_event1(Default::default(), true);
        assert_eq!(
            menu.multiplayer.browser.selected,
            Some(0),
            "Host retains the dispatcher target"
        );
        menu.mouse_button(false);
        assert!(menu.multiplayer.page == Page::Browser);
        menu.pointer([30., 70.]);
        menu.mouse_button(true);
        menu.desktop_ui_event1(Default::default(), true);
        menu.mouse_button(false);
        assert_eq!(
            menu.multiplayer.browser.selected,
            Some(1),
            "release admits another child"
        );

        let (mut panel, state) = setup::held_fixture();
        panel.network_mode();
        menu.multiplayer.setup_panel = panel;
        menu.multiplayer.setup = Some(state);
        menu.multiplayer.page = Page::Setup;
        let setup::Outcome::Roster(before) = menu.multiplayer.setup.as_mut().unwrap().confirm()
        else {
            panic!("setup")
        };
        menu.pointer([525., 415.]);
        menu.mouse_button(true);
        menu.pointer([350., 150.]);
        for _ in 0..16 {
            menu.desktop_ui_event1(Default::default(), true);
        }
        menu.mouse_button(false);
        assert_eq!(
            menu.multiplayer.setup.as_mut().unwrap().confirm(),
            setup::Outcome::Roster(before)
        );
    }

    #[test]
    fn network_session_name_shares_the_profile_preference_on_commit_and_confirmation() {
        let scratch = tempfile::tempdir().unwrap();
        let saved = crate::save_menu::selected_profile_root(scratch.path(), b"Trial");
        let path = crate::profile_settings::session_name_path(&saved);
        crate::profile_settings::save_session_name(&path, b"Offline table").unwrap();
        let mut menu = Menu::routing_test_fixture(scratch.path());
        menu.profile.visible = false;
        let mut route = tests::test_route();
        route.scripts = scratch.path().join("scripts");
        route.browser_panel = BrowserPanel::input_fixture();
        let (mut panel, state) = setup::held_fixture();
        panel.network_mode();
        route.setup_panel = panel;
        let catalog = state.catalog;
        for level in &catalog.levels {
            let dir = route
                .scripts
                .join(std::str::from_utf8(level.directory()).unwrap());
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("hub.lua"), b"").unwrap();
        }
        std::fs::create_dir_all(route.scripts.join("MAPS/Multiplayer")).unwrap();
        for dir in ["MAPS", "MAPS/Multiplayer"] {
            std::fs::write(
                route.scripts.join(dir).join("empty.lua"),
                b"-- invented map",
            )
            .unwrap();
        }
        route.open(catalog.clone(), b"Trial", 0, saved.clone());
        menu.multiplayer = route;
        let click = |menu: &mut Menu, point| {
            menu.pointer(point);
            menu.mouse_button(true);
            menu.mouse_button(false);
        };
        let host = center(menu.multiplayer.browser_panel.control_bounds(0));
        click(&mut menu, host);
        let name = |menu: &Menu| {
            menu.multiplayer
                .setup
                .as_ref()
                .unwrap()
                .session_name()
                .to_vec()
        };
        assert_eq!(name(&menu), b"Offline table");
        let rename = |menu: &mut Menu, text| {
            click(menu, [320., 70.]);
            for _ in 0..32 {
                menu.erase();
            }
            menu.input(text);
        };
        rename(&mut menu, "Network table");
        menu.key(
            &winit::keyboard::Key::Named(winit::keyboard::NamedKey::Enter),
            false,
            false,
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"Network table");
        click(&mut menu, [585., 415.]);
        click(&mut menu, host);
        assert_eq!(name(&menu), b"Network table");
        rename(&mut menu, "Confirmed table");
        menu.multiplayer.browser.port = 0;
        click(&mut menu, [525., 415.]);
        assert_eq!(std::fs::read(&path).unwrap(), b"Confirmed table");
        let mut relaunched = tests::test_route();
        relaunched.scripts = menu.multiplayer.scripts.clone();
        relaunched.browser_panel = BrowserPanel::input_fixture();
        let (mut panel, _) = setup::held_fixture();
        panel.network_mode();
        relaunched.setup_panel = panel;
        relaunched.open(catalog.clone(), b"Trial", 0, saved.clone());
        menu.multiplayer = relaunched;
        click(&mut menu, host);
        assert_eq!(name(&menu), b"Confirmed table");
        menu.multiplayer.open(
            catalog.clone(),
            b"Spare",
            1,
            crate::save_menu::selected_profile_root(scratch.path(), b"Spare"),
        );
        click(&mut menu, host);
        assert_eq!(name(&menu), b"Spare");
        menu.multiplayer.configure_launch(Options {
            mode: Some(Mode::Host),
            session_name: Some(b"Launch table".to_vec()),
            ..Options::default()
        });
        menu.multiplayer.open(catalog, b"Trial", 0, saved);
        assert_eq!(
            name(&menu),
            b"Launch table",
            "explicit launch keeps precedence"
        );
    }

    #[test]
    fn mode3_network_host_and_lobby_menu_route_obeys_row_authority() {
        let scratch = tempfile::tempdir().unwrap();
        let mut menu = Menu::routing_test_fixture(scratch.path());
        let mut route = tests::test_route();
        let (mut panel, state) = setup::held_fixture();
        panel.network_mode();
        route.setup_panel = panel;
        route.setup = Some(state);
        route.page = Page::Setup;
        menu.multiplayer = route;
        for (point, across) in [([525., 415.], [585., 415.]), ([585., 415.], [525., 415.])] {
            sequence(&mut menu, point, across);
            assert!(menu.multiplayer.page == Page::Setup);
            assert!(menu.multiplayer.worker.is_none());
        }
        silent(&mut menu, [320., 70.]); // editable name
        menu.multiplayer.busy = true;
        silent(&mut menu, [525., 415.]);
        menu.multiplayer.busy = false;

        let mut snapshot = tests::probe_selection(b"trial.lua", 2300).snapshot;
        for (row, slot) in snapshot.rows.iter_mut().enumerate() {
            slot.player.kind = if row == 0 {
                RowKind::Human
            } else {
                RowKind::Ai
            };
            slot.player.token = row as i8;
            slot.player.ready = true;
            slot.player.name = format!("Trial{row}").into_bytes();
            slot.peer = (row == 0).then_some(0);
        }
        snapshot.validate().unwrap();
        menu.multiplayer.page = Page::Lobby;
        menu.multiplayer.roster_panel.test_lobby_controls();
        menu.multiplayer.view = Some(View {
            snapshot: snapshot.clone(),
            host: true,
            local_peer: 0,
            address: "127.0.0.1:2300".parse().unwrap(),
        });
        for id in (0..12).chain(13..19).chain([24, 25]) {
            let point = center(menu.multiplayer.roster_panel.action_bounds(id).unwrap());
            let across = center(
                menu.multiplayer
                    .roster_panel
                    .action_bounds(if id == 24 { 25 } else { 24 })
                    .unwrap(),
            );
            sequence(&mut menu, point, across);
            assert_eq!(menu.multiplayer.view.as_ref().unwrap().snapshot, snapshot);
            assert!(menu.multiplayer.page == Page::Lobby);
            assert!(menu.multiplayer.request.is_none());
        }
        for id in [12, 19, 20, 21, 22, 23] {
            let point = center(menu.multiplayer.roster_panel.action_bounds(id).unwrap());
            silent(&mut menu, point);
        }
        silent(&mut menu, [150., 110.]); // name
        silent(&mut menu, [150., 310.]); // chat
        // Each remote local player gets its own Ready and character controls;
        // other rows, type toggles and Start remain outside client authority.
        for local in 1..6 {
            let mut client = snapshot.clone();
            for (row, slot) in client.rows.iter_mut().enumerate() {
                slot.player.kind = RowKind::Human;
                slot.peer = Some(row as u8);
                slot.player.ready = row != local;
            }
            client.validate().unwrap();
            let view = menu.multiplayer.view.as_mut().unwrap();
            view.snapshot = client.clone();
            view.host = false;
            view.local_peer = local as u8;
            let back = center(menu.multiplayer.roster_panel.action_bounds(24).unwrap());
            for id in [local * 2, local * 2 + 1, 18 + local] {
                let point = center(menu.multiplayer.roster_panel.action_bounds(id).unwrap());
                sequence(&mut menu, point, back);
                assert_eq!(menu.multiplayer.view.as_ref().unwrap().snapshot, client);
            }
            for id in [0, 1, 12 + local, 18, 25] {
                let point = center(menu.multiplayer.roster_panel.action_bounds(id).unwrap());
                silent(&mut menu, point);
            }
            menu.multiplayer.view.as_mut().unwrap().snapshot.rows[local]
                .player
                .ready = true;
            for id in [local * 2, local * 2 + 1] {
                let point = center(menu.multiplayer.roster_panel.action_bounds(id).unwrap());
                silent(&mut menu, point);
            }
        }
        let back = center(menu.multiplayer.roster_panel.action_bounds(24).unwrap());
        menu.pointer(back);
        menu.mouse_button(true);
        assert!(menu.light_click_on_held_entry());
        assert!(menu.multiplayer.page == Page::Lobby);
        menu.mouse_button(false);
        assert!(!menu.light_click_on_held_entry());
        assert!(menu.multiplayer.page == Page::Browser);
    }

    #[test]
    fn mode3_browser_and_map_popup_menu_route_preserves_release_cancellation() {
        let scratch = tempfile::tempdir().unwrap();
        let mut menu = Menu::routing_test_fixture(scratch.path());
        let mut route = tests::test_route();
        route.browser_panel = BrowserPanel::input_fixture();
        let selection = tests::probe_selection(b"trial.lua", 2300);
        route.browser.address = selection.address.to_string();
        route.browser.results.push(selection);
        route.browser.selected = Some(0);
        menu.multiplayer = route;
        let before = menu.multiplayer.browser.results[0].snapshot.clone();
        for id in [0, 4, 5] {
            let point = center(menu.multiplayer.browser_panel.control_bounds(id));
            let across =
                center(
                    menu.multiplayer
                        .browser_panel
                        .control_bounds(if id == 5 { 0 } else { 5 }),
                );
            sequence(&mut menu, point, across);
            assert!(menu.multiplayer.page == Page::Browser);
            assert!(menu.multiplayer.worker.is_none());
            assert_eq!(menu.multiplayer.browser.results[0].snapshot, before);
        }
        silent(&mut menu, [30., 58.]); // session row
        silent(&mut menu, [30., 350.]); // blank list/information
        menu.multiplayer.browser.selected = None;
        silent(&mut menu, [160., 415.]); // disabled Join
        menu.multiplayer.browser.join_only = true;
        silent(&mut menu, [60., 415.]); // hidden Host
        menu.multiplayer.visible = false;
        silent(&mut menu, [260., 415.]); // hidden browser
        menu.multiplayer.visible = true;
        menu.multiplayer.page = Page::Waiting;
        for status in [MapStatus::Overwrite, MapStatus::Downloading] {
            menu.multiplayer.map_prompt = Some(status);
            let controls = menu.multiplayer.waiting_controls();
            for (index, (_, bounds, _, _)) in controls.iter().enumerate() {
                if controls.len() == 2 {
                    sequence(&mut menu, center(*bounds), center(controls[1 - index].1));
                } else {
                    one_button_sequence(&mut menu, center(*bounds));
                }
                assert_eq!(menu.multiplayer.map_prompt, Some(status));
                assert!(menu.multiplayer.page == Page::Waiting);
            }
            silent(&mut menu, [320., 200.]); // popup body
            menu.multiplayer.busy = true;
            silent(&mut menu, center(controls[0].1));
            menu.multiplayer.busy = false;
        }
    }

    #[test]
    fn password_entry_masks_text_and_wrong_password_shows_user_notice() {
        let mut route = tests::test_route();
        route.browser_panel = BrowserPanel::input_fixture();
        route.visible = true;

        // Focus password field (id 8), type password, verify masking and backspace.
        route
            .activate_inner(Some(Target::Browser(8)), None)
            .unwrap();
        assert!(route.is_editing());
        assert!(route.browser.password_editing);
        assert!(!route.browser.editing);
        route.text("s3cr3t!");
        assert_eq!(route.browser.password, "s3cr3t!");
        assert_eq!(masked_password(&route.browser.password), b"*******");
        assert!(route.browser.address.is_empty());
        route.erase();
        assert_eq!(route.browser.password, "s3cr3t");
        assert_eq!(masked_password(&route.browser.password), b"******");

        // Loopback host with password "correct-pass".
        let host = Handle::open_isolated(
            Open::Host {
                address: "127.0.0.1:0".parse().unwrap(),
                snapshot: Snapshot::host(
                    Settings {
                        name: b"Locked".to_vec(),
                        level: 300001,
                        parameter_bits: 10000f32.to_bits(),
                        difficulty: 0,
                        map: b"a.lua".to_vec(),
                        map_checksum: 0,
                        release: Release::V1_4,
                    },
                    b"Host".to_vec(),
                    0,
                )
                .unwrap(),
                token_names: route.token_names.clone(),
            }
            .with_password(b"correct-pass"),
            None,
        )
        .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let host_addr = loop {
            if let Some(Update::Lobby(view)) = host.poll() {
                break view.address;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        let probe = Handle::open_isolated(Open::Probe(host_addr), None).unwrap();
        let selection = loop {
            if let Some(Update::Probed(sel)) = probe.poll() {
                break sel;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        };

        // Join with wrong password -> returns to browser with "Wrong password" notice.
        route.name = b"Guest".to_vec();
        route.browser.password = "wrong-pass".into();
        route.join(selection.clone(), |open, _| {
            Handle::open_isolated(open, None)
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while route.notices.is_empty() {
            route.poll();
            let _ = host.poll();
            assert!(
                std::time::Instant::now() < deadline,
                "expected wrong password notice"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let (title, body) = route.notices.remove(0);
        assert_eq!(title, openmt2001::engine_wording::WRONG_PASSWORD_TITLE);
        assert!(body.contains("Wrong password"), "unexpected body: {body}");
        assert_eq!(route.page, Page::Browser);

        // Retry with correct password -> enters Page::Lobby cleanly.
        route.browser.password = "correct-pass".into();
        route.join(selection, |open, _| Handle::open_isolated(open, None));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while route.page != Page::Lobby {
            route.poll();
            let _ = host.poll();
            assert!(
                std::time::Instant::now() < deadline,
                "correct password join did not reach lobby"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(route.view.as_ref().unwrap().role(), JoinRole::Player);
    }

    #[test]
    fn spectator_lobby_is_read_only_and_reconnect_credentials_enable_button() {
        let mut route = tests::test_route();
        route.browser_panel = BrowserPanel::input_fixture();
        route.visible = true;

        // Reconnect control (id 10) is disabled until credentials are retained.
        let reconnect_enabled = |r: &Route| {
            r.browser_controls()
                .into_iter()
                .find(|c| c.0 == 10)
                .unwrap()
                .3
        };
        assert!(!reconnect_enabled(&route));
        let creds = ReconnectCredentials {
            address: "127.0.0.1:2310".parse().unwrap(),
            session: [0x55; 16],
            slot: 1,
            token: [0x99; 16],
            name: b"Player".to_vec(),
        };
        route.retain_reconnect(Some(creds.clone()));
        assert_eq!(route.reconnect_credentials(), Some(&creds));
        assert!(reconnect_enabled(&route));
        route.retain_reconnect(None);
        assert!(!reconnect_enabled(&route));

        // Spectate button (id 9) enables as soon as a valid direct IP is entered.
        let spectate_enabled = |r: &Route| {
            r.browser_controls()
                .into_iter()
                .find(|c| c.0 == 9)
                .unwrap()
                .3
        };
        assert!(!spectate_enabled(&route));
        route.browser.address = "127.0.0.1:2310".into();
        assert!(spectate_enabled(&route));

        // Join a loopback host as a spectator via Route::spectate and verify
        // read-only lobby state (only Back id 24 enabled, focus cleared).
        let host = Handle::open_isolated(
            Open::Host {
                address: "127.0.0.1:0".parse().unwrap(),
                snapshot: Snapshot::host(
                    Settings {
                        name: b"Watchable".to_vec(),
                        level: 300001,
                        parameter_bits: 10000f32.to_bits(),
                        difficulty: 0,
                        map: b"a.lua".to_vec(),
                        map_checksum: 0,
                        release: Release::V1_4,
                    },
                    b"Host".to_vec(),
                    0,
                )
                .unwrap(),
                token_names: route.token_names.clone(),
            },
            None,
        )
        .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let host_addr = loop {
            if let Some(Update::Lobby(view)) = host.poll() {
                break view.address;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        route.name = b"Watcher".to_vec();
        route.spectate(host_addr, |open, _| Handle::open_isolated(open, None));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while route.page != Page::Lobby {
            route.poll();
            let _ = host.poll();
            assert!(
                std::time::Instant::now() < deadline,
                "spectator did not reach lobby"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(route.view.as_ref().unwrap().role(), JoinRole::Spectator);
        assert!(route.lobby_focus == LobbyFocus::None);
        for id in 0..26 {
            assert_eq!(
                route.enabled(id),
                id == 24,
                "spectator lobby control {id} must be disabled except Back (24)"
            );
        }
    }
}
