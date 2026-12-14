//! What the setup window knows and how it changes: a plain state machine with
//! no window, no graphics and no threads. Input and worker answers come in as
//! `Event`s; what has to happen outside (read a file, open a chooser, tell the
//! setup process) goes out as `Effect`s. The window code only executes them.
use super::protocol::{FromWindow, ToWindow};
use std::path::{Path, PathBuf};

pub(super) type Id = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Iso,
    DiscFolder,
    Installed,
}

/// What reading a chosen source found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SourceInfo {
    pub path: PathBuf,
    pub kind: Kind,
    /// The file or folder name the person chose.
    pub name: String,
    /// "1.0", "1.2", "1.3", "1.4" or "unrecognized".
    pub version: String,
    /// The language folder ("usa") the game will run in; empty when unknown.
    pub locale: String,
    /// Every language folder the copy offers, the default first. One entry,
    /// or none, means there is nothing to choose.
    pub locales: Vec<String>,
    /// The size to show: the image file, or the game's files.
    pub bytes: u64,
    /// What a copy writes (0 for an installed game: nothing is copied).
    pub copy_bytes: u64,
}
impl SourceInfo {
    pub fn needs_copy(&self) -> bool {
        self.kind != Kind::Installed
    }
    /// Nothing a patch brings is missing from a 1.4 copy.
    pub fn is_current(&self) -> bool {
        self.version == "1.4"
    }
    /// The copy holds more than one language to choose from.
    pub fn offers_languages(&self) -> bool {
        self.locales.len() > 1
    }
    /// Moves to the next language the copy offers, around to the first.
    fn next_language(&mut self) {
        if !self.offers_languages() {
            return;
        }
        let at = self
            .locales
            .iter()
            .position(|code| code.eq_ignore_ascii_case(&self.locale))
            .map_or(0, |at| (at + 1) % self.locales.len());
        self.locale = self.locales[at].clone();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PatchInfo {
    pub path: PathBuf,
    pub name: String,
    /// "1.2", "1.3", "1.4", or empty when the file does not say.
    pub version: String,
}

/// A pick that setup cannot use, in plain words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Rejection {
    pub message: String,
    /// One safe choice setup found beside it.
    pub alternative: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SourceState {
    Empty,
    Checking { id: Id, name: String },
    Ready { info: SourceInfo, found: bool },
    Rejected { name: String, rejection: Rejection },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PatchState {
    /// No row: nothing chosen yet, or the copy is already 1.4.
    Hidden,
    Searching,
    /// Nothing beside the game: a quiet way to add one.
    NoneFound,
    Checking {
        id: Id,
    },
    Found {
        info: PatchInfo,
        enabled: bool,
    },
    /// A patch the person added that cannot be used.
    Problem {
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Destination {
    pub path: PathBuf,
    /// Free bytes on its disk, once known.
    pub free: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Control {
    ChooseIso,
    ChooseFolder,
    UseAlternative,
    /// Switches to the next language of a copy that holds several.
    Language,
    PatchCheckbox,
    PatchChange,
    PatchAdd,
    DestinationChange,
    Cancel,
    Primary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pick {
    Iso,
    Folder,
    Patch,
    Destination,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Screen {
    Form,
    Working,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Working {
    /// What setup is doing, in words.
    pub phase: String,
    /// How far, when it can be measured.
    pub fraction: Option<f32>,
    pub done: u64,
    pub total: u64,
    pub file: String,
}

#[derive(Clone, Debug)]
pub(super) enum Event {
    Click(Control),
    Escape,
    Enter,
    CloseRequested,
    /// A file or folder dropped on the window.
    Dropped(PathBuf),
    /// A drag is over the window (true) or has left it (false).
    DragOver(bool),
    Picked(Pick, Option<PathBuf>),
    PickFailed,
    /// A message for setup could not be sent, so setup will not answer it.
    SendFailed,
    Inspected(Id, Result<SourceInfo, Rejection>),
    PatchSearched(Id, Option<PatchInfo>),
    PatchChecked(Id, Result<PatchInfo, String>),
    Space(PathBuf, Option<u64>),
    /// A game the search found on this computer.
    Found(Option<PathBuf>),
    Setup(ToWindow),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Effect {
    Inspect(Id, PathBuf),
    SearchPatch(Id, PathBuf, String),
    CheckPatch(Id, PathBuf),
    CheckSpace(PathBuf),
    Pick(Pick),
    Send(FromWindow),
    Exit,
}

pub(super) struct Model {
    pub screen: Screen,
    pub source: SourceState,
    pub patch: PatchState,
    pub destination: Destination,
    /// Words from setup about why the last attempt did not work.
    pub banner: Option<String>,
    /// A drag is over the window.
    pub drag_over: bool,
    /// A chooser is open: the controls wait for it.
    pub picking: bool,
    /// Files dropped on the window reach it. Not on every desktop: the
    /// drop hint is only shown where a drop works.
    pub drops: bool,
    pub working: Working,
    next_id: Id,
    source_id: Id,
    found_id: Option<Id>,
}

/// The space a copy needs on top of its files, as setup itself asks for it.
pub(super) fn required_space(bytes: u64) -> u64 {
    bytes.saturating_add((bytes / 20).max(64 * 1024 * 1024))
}
fn is_exe(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
}
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

impl Model {
    pub fn new(destination: PathBuf) -> Self {
        Self {
            screen: Screen::Form,
            source: SourceState::Empty,
            patch: PatchState::Hidden,
            destination: Destination {
                path: destination,
                free: None,
            },
            banner: None,
            drag_over: false,
            picking: false,
            drops: true,
            working: Working {
                phase: String::new(),
                fraction: None,
                done: 0,
                total: 0,
                file: String::new(),
            },
            next_id: 1,
            source_id: 0,
            found_id: None,
        }
    }

    pub fn ready_source(&self) -> Option<&SourceInfo> {
        match &self.source {
            SourceState::Ready { info, .. } => Some(info),
            _ => None,
        }
    }
    /// The patch that will be applied, if one is chosen.
    pub fn chosen_patch(&self) -> Option<&PatchInfo> {
        match &self.patch {
            PatchState::Found {
                info,
                enabled: true,
            } => Some(info),
            _ => None,
        }
    }
    /// Whether the game files are copied into the engine's own folder: a disc
    /// is always copied; an installed game is copied only to be patched.
    pub fn copies(&self) -> bool {
        self.ready_source()
            .is_some_and(|info| info.needs_copy() || self.chosen_patch().is_some())
    }
    /// About how much a copy needs; zero when it cannot be known.
    pub fn space_needed(&self) -> u64 {
        let Some(info) = self.ready_source() else {
            return 0;
        };
        if info.copy_bytes == 0 {
            return 0;
        }
        // A patched disc is copied twice before the first copy is dropped.
        let copies = if self.chosen_patch().is_some() { 2 } else { 1 };
        required_space(info.copy_bytes.saturating_mul(copies))
    }
    pub fn space_short(&self) -> bool {
        self.copies()
            && self
                .destination
                .free
                .is_some_and(|free| free < self.space_needed())
    }
    /// A source that is ready, with enough room when it is copied, and no
    /// patch still being looked for or read: pressing Install while the
    /// search runs would start without a patch that was about to be found.
    pub fn can_start(&self) -> bool {
        self.screen == Screen::Form
            && !self.picking
            && self.ready_source().is_some()
            && !matches!(
                self.patch,
                PatchState::Searching | PatchState::Checking { .. }
            )
            && !self.space_short()
    }
    pub fn enabled(&self, control: Control) -> bool {
        if self.screen == Screen::Working {
            return control == Control::Cancel;
        }
        match control {
            Control::Cancel => true,
            Control::Primary => self.can_start(),
            Control::UseAlternative => matches!(
                &self.source,
                SourceState::Rejected {
                    rejection: Rejection {
                        alternative: Some(_),
                        ..
                    },
                    ..
                }
            ),
            Control::Language => {
                self.ready_source()
                    .is_some_and(SourceInfo::offers_languages)
                    && !self.picking
            }
            Control::PatchCheckbox | Control::PatchChange => {
                matches!(self.patch, PatchState::Found { .. }) && !self.picking
            }
            Control::PatchAdd => {
                matches!(
                    self.patch,
                    PatchState::NoneFound | PatchState::Problem { .. }
                ) && !self.picking
            }
            Control::DestinationChange => self.copies() && !self.picking,
            Control::ChooseIso | Control::ChooseFolder => !self.picking,
        }
    }
    /// Something is moving on screen, so the window must keep redrawing.
    pub fn animating(&self) -> bool {
        self.screen == Screen::Working
            || matches!(self.source, SourceState::Checking { .. })
            || matches!(
                self.patch,
                PatchState::Searching | PatchState::Checking { .. }
            )
    }

    fn id(&mut self) -> Id {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Start reading a source the person chose, dropped or was offered.
    fn select(&mut self, path: PathBuf, found: bool) -> Vec<Effect> {
        let id = self.id();
        self.source_id = id;
        self.found_id = found.then_some(id);
        self.source = SourceState::Checking {
            id,
            name: file_name(&path),
        };
        self.patch = PatchState::Hidden;
        self.banner = None;
        vec![Effect::Inspect(id, path)]
    }

    fn start(&mut self) -> Vec<Effect> {
        let Some(info) = self.ready_source().cloned() else {
            return Vec::new();
        };
        let send = FromWindow::Install {
            source: info.path.clone(),
            patch: self.chosen_patch().map(|patch| patch.path.clone()),
            destination: self.copies().then(|| self.destination.path.clone()),
            locale: Some(info.locale.clone()).filter(|code| !code.is_empty()),
        };
        self.screen = Screen::Working;
        self.banner = None;
        self.working = Working {
            phase: super::copy::COPYING.into(),
            fraction: None,
            done: 0,
            total: 0,
            file: String::new(),
        };
        vec![Effect::Send(send)]
    }

    fn cancel(&mut self) -> Vec<Effect> {
        vec![Effect::Send(FromWindow::Cancel), Effect::Exit]
    }

    /// The chooser could not open. Where files can be dropped on the window
    /// that is the way around it; where they cannot, the banner says how else
    /// to carry on, not to drop a file that will never arrive.
    pub fn picker_failed(&mut self) {
        self.picking = false;
        self.banner = Some(
            if self.drops {
                super::copy::PICKER_FAILED
            } else {
                super::copy::PICKER_FAILED_NO_DROP
            }
            .into(),
        );
    }

    pub fn update(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Click(control) => self.click(control),
            Event::Escape | Event::CloseRequested => self.cancel(),
            Event::Enter if self.can_start() => self.start(),
            Event::Enter => Vec::new(),
            Event::DragOver(over) => {
                self.drag_over = over && self.screen == Screen::Form;
                Vec::new()
            }
            Event::Dropped(path) => {
                self.drag_over = false;
                if self.screen != Screen::Form || self.picking {
                    return Vec::new();
                }
                self.add_path(path, false)
            }
            Event::Picked(pick, path) => {
                self.picking = false;
                let Some(path) = path else {
                    return Vec::new();
                };
                match pick {
                    Pick::Iso | Pick::Folder => self.select(path, false),
                    Pick::Patch => self.check_patch(path),
                    Pick::Destination => {
                        self.destination = Destination {
                            path: path.clone(),
                            free: None,
                        };
                        vec![Effect::CheckSpace(path)]
                    }
                }
            }
            Event::PickFailed => {
                self.picker_failed();
                Vec::new()
            }
            Event::SendFailed => {
                // Nothing will answer a choice that was never sent: back to
                // the form with the choice intact, rather than a progress
                // screen that never moves.
                self.screen = Screen::Form;
                self.banner = Some(super::copy::SEND_FAILED.into());
                Vec::new()
            }
            Event::Inspected(id, result) => self.inspected(id, result),
            Event::PatchSearched(id, found) => {
                if id == self.source_id && self.patch == PatchState::Searching {
                    self.patch = match found {
                        Some(info) => PatchState::Found {
                            info,
                            enabled: true,
                        },
                        None => PatchState::NoneFound,
                    };
                }
                Vec::new()
            }
            Event::PatchChecked(id, result) => {
                if self.patch != (PatchState::Checking { id }) {
                    return Vec::new();
                }
                self.patch = match result {
                    Ok(info) => PatchState::Found {
                        info,
                        enabled: true,
                    },
                    Err(message) => PatchState::Problem { message },
                };
                Vec::new()
            }
            Event::Space(path, free) => {
                if path == self.destination.path {
                    self.destination.free = free;
                }
                Vec::new()
            }
            Event::Found(Some(path)) => {
                if self.source == SourceState::Empty && self.screen == Screen::Form {
                    self.select(path, true)
                } else {
                    Vec::new()
                }
            }
            Event::Found(None) => Vec::new(),
            Event::Setup(message) => self.setup_says(message),
        }
    }

    fn click(&mut self, control: Control) -> Vec<Effect> {
        if !self.enabled(control) {
            return Vec::new();
        }
        match control {
            Control::ChooseIso => self.pick(Pick::Iso),
            Control::ChooseFolder => self.pick(Pick::Folder),
            Control::PatchChange | Control::PatchAdd => self.pick(Pick::Patch),
            Control::DestinationChange => self.pick(Pick::Destination),
            Control::UseAlternative => {
                let alternative = match &self.source {
                    SourceState::Rejected { rejection, .. } => rejection.alternative.clone(),
                    _ => None,
                };
                alternative.map_or_else(Vec::new, |path| self.select(path, false))
            }
            Control::Language => {
                if let SourceState::Ready { info, .. } = &mut self.source {
                    info.next_language();
                }
                Vec::new()
            }
            Control::PatchCheckbox => {
                if let PatchState::Found { enabled, .. } = &mut self.patch {
                    *enabled = !*enabled;
                }
                Vec::new()
            }
            Control::Cancel => self.cancel(),
            Control::Primary => self.start(),
        }
    }
    fn pick(&mut self, pick: Pick) -> Vec<Effect> {
        self.picking = true;
        self.banner = None;
        vec![Effect::Pick(pick)]
    }

    /// A file dropped on the window, or chosen as one thing or the other: a
    /// patch beside a game that wants one is a patch; anything else is a game.
    fn add_path(&mut self, path: PathBuf, found: bool) -> Vec<Effect> {
        let wants_patch =
            self.ready_source().is_some_and(|info| !info.is_current()) && is_exe(&path);
        if wants_patch {
            self.check_patch(path)
        } else {
            self.select(path, found)
        }
    }

    fn check_patch(&mut self, path: PathBuf) -> Vec<Effect> {
        if self.ready_source().is_none() {
            self.banner = Some(super::copy::PATCH_NEEDS_GAME.into());
            return Vec::new();
        }
        let id = self.id();
        self.patch = PatchState::Checking { id };
        vec![Effect::CheckPatch(id, path)]
    }

    fn inspected(&mut self, id: Id, result: Result<SourceInfo, Rejection>) -> Vec<Effect> {
        if id != self.source_id {
            return Vec::new();
        }
        let name = match &self.source {
            SourceState::Checking { name, .. } => name.clone(),
            _ => return Vec::new(),
        };
        match result {
            Ok(info) => {
                let mut effects = Vec::new();
                if info.is_current() {
                    self.patch = PatchState::Hidden;
                } else {
                    self.patch = PatchState::Searching;
                    effects.push(Effect::SearchPatch(
                        id,
                        info.path.clone(),
                        info.version.clone(),
                    ));
                }
                let found = self.found_id == Some(id);
                self.source = SourceState::Ready { info, found };
                effects.push(Effect::CheckSpace(self.destination.path.clone()));
                effects
            }
            Err(rejection) => {
                self.patch = PatchState::Hidden;
                self.source = SourceState::Rejected { name, rejection };
                Vec::new()
            }
        }
    }

    fn setup_says(&mut self, message: ToWindow) -> Vec<Effect> {
        match message {
            ToWindow::Phase { text } => {
                self.screen = Screen::Working;
                self.working.phase = text;
                self.working.fraction = None;
                Vec::new()
            }
            ToWindow::Progress { done, total, file } => {
                self.screen = Screen::Working;
                self.working.fraction = Some(if total == 0 {
                    1.
                } else {
                    (done as f64 / total as f64).clamp(0., 1.) as f32
                });
                self.working.done = done;
                self.working.total = total;
                self.working.file = file;
                Vec::new()
            }
            ToWindow::Problem { text } => {
                self.screen = Screen::Form;
                self.banner = Some(text);
                Vec::new()
            }
            ToWindow::Close => vec![Effect::Exit],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(kind: Kind, version: &str, copy_bytes: u64) -> SourceInfo {
        SourceInfo {
            path: PathBuf::from("/games/MonopolyTycoon.iso"),
            kind,
            name: "MonopolyTycoon.iso".into(),
            version: version.into(),
            locale: "usa".into(),
            locales: vec!["usa".into()],
            bytes: 97 << 20,
            copy_bytes,
        }
    }
    fn patch(version: &str) -> PatchInfo {
        PatchInfo {
            path: format!("/games/mtpatch{}.exe", version.replace('.', "_")).into(),
            name: format!("mtpatch{}.exe", version.replace('.', "_")),
            version: version.into(),
        }
    }
    fn model() -> Model {
        let mut model = Model::new("/data/OpenMT2001/game-data".into());
        model.destination.free = Some(60 << 30);
        model
    }
    /// Choose a source and let the worker answer.
    fn ready(model: &mut Model, source: SourceInfo) -> Vec<Effect> {
        let effects = model.update(Event::Dropped(source.path.clone()));
        let Some(Effect::Inspect(id, _)) = effects.first() else {
            panic!("no inspection: {effects:?}");
        };
        let id = *id;
        model.update(Event::Inspected(id, Ok(source)))
    }

    /// Choose a source, let the worker answer, and let the search for a patch
    /// find nothing, so the copy can start.
    fn settled(model: &mut Model, source: SourceInfo) {
        let effects = ready(model, source);
        for effect in effects {
            if let Effect::SearchPatch(id, ..) = effect {
                model.update(Event::PatchSearched(id, None));
            }
        }
    }

    #[test]
    fn a_new_window_asks_for_a_game_and_cannot_start() {
        let model = model();
        assert_eq!(model.source, SourceState::Empty);
        assert!(!model.can_start());
        assert!(!model.enabled(Control::Primary));
        assert!(model.enabled(Control::ChooseIso) && model.enabled(Control::Cancel));
        assert!(!model.animating());
    }

    #[test]
    fn choosing_a_source_reads_it_in_the_background_and_keeps_the_window_live() {
        let mut model = model();
        let effects = model.update(Event::Dropped("/games/MonopolyTycoon.iso".into()));
        assert!(
            matches!(effects.as_slice(), [Effect::Inspect(_, path)] if path.ends_with("MonopolyTycoon.iso"))
        );
        assert!(matches!(
            &model.source,
            SourceState::Checking { name, .. } if name == "MonopolyTycoon.iso"
        ));
        assert!(model.animating(), "a spinner shows while it is read");
        assert!(!model.can_start());
        // Still answers to clicks while the worker reads.
        assert!(model.enabled(Control::ChooseFolder));
    }

    #[test]
    fn an_old_answer_for_an_earlier_pick_is_ignored() {
        let mut model = model();
        let first = model.update(Event::Dropped("/a.iso".into()));
        let Effect::Inspect(first, _) = first[0].clone() else {
            panic!()
        };
        model.update(Event::Dropped("/b.iso".into()));
        let effects = model.update(Event::Inspected(first, Ok(info(Kind::Iso, "1.0", 1))));
        assert!(effects.is_empty());
        assert!(matches!(model.source, SourceState::Checking { .. }));
    }

    #[test]
    fn a_ready_disc_searches_for_a_patch_and_checks_the_disk() {
        let mut model = model();
        let effects = ready(&mut model, info(Kind::Iso, "1.0", 2 << 30));
        assert!(matches!(
            effects.as_slice(),
            [Effect::SearchPatch(_, _, version), Effect::CheckSpace(_)] if version == "1.0"
        ));
        assert_eq!(model.patch, PatchState::Searching);
        assert!(model.copies());
        let Effect::SearchPatch(id, ..) = effects[0].clone() else {
            panic!()
        };
        // The search decides whether a patch is applied, so it is waited for.
        assert!(!model.can_start());
        assert!(!model.enabled(Control::Primary));
        assert!(model.update(Event::Enter).is_empty());
        assert!(model.update(Event::Click(Control::Primary)).is_empty());
        assert_eq!(model.screen, Screen::Form, "nothing was started");
        assert!(model.animating(), "the row keeps its spinner meanwhile");
        // The answer arrives: Install works, with the patch that was found.
        model.update(Event::PatchSearched(id, Some(patch("1.4"))));
        assert!(model.can_start());
        let start = model.update(Event::Enter);
        assert!(matches!(
            start.as_slice(),
            [Effect::Send(FromWindow::Install { patch: Some(p), .. })] if p.ends_with("mtpatch1_4.exe")
        ));
    }

    #[test]
    fn an_installed_game_waits_for_the_patch_search_too_and_none_found_unblocks_it() {
        let mut model = model();
        let effects = ready(&mut model, info(Kind::Installed, "1.2", 0));
        let Effect::SearchPatch(id, ..) = effects[0].clone() else {
            panic!()
        };
        assert!(!model.can_start());
        model.update(Event::PatchSearched(id, None));
        assert_eq!(model.patch, PatchState::NoneFound);
        assert!(model.can_start());
    }

    #[test]
    fn a_1_4_copy_shows_no_patch_row_and_an_installed_game_shows_no_install_row() {
        let mut model = model();
        ready(&mut model, info(Kind::Installed, "1.4", 0));
        assert_eq!(model.patch, PatchState::Hidden);
        assert!(!model.copies());
        assert!(model.can_start());
        assert!(!model.enabled(Control::DestinationChange));
    }

    #[test]
    fn a_patch_found_beside_the_game_is_applied_unless_unchecked() {
        let mut model = model();
        let effects = ready(&mut model, info(Kind::Iso, "1.0", 2 << 30));
        let Effect::SearchPatch(id, ..) = effects[0].clone() else {
            panic!()
        };
        model.update(Event::PatchSearched(id, Some(patch("1.4"))));
        assert_eq!(model.chosen_patch(), Some(&patch("1.4")));
        model.update(Event::Click(Control::PatchCheckbox));
        assert_eq!(model.chosen_patch(), None);
        model.update(Event::Click(Control::PatchCheckbox));
        let start = model.update(Event::Click(Control::Primary));
        assert!(matches!(
            start.as_slice(),
            [Effect::Send(FromWindow::Install { patch: Some(p), .. })] if p.ends_with("mtpatch1_4.exe")
        ));
    }

    #[test]
    fn no_patch_found_is_quiet_and_adding_one_is_optional() {
        let mut model = model();
        let effects = ready(&mut model, info(Kind::Iso, "1.0", 2 << 30));
        let Effect::SearchPatch(id, ..) = effects[0].clone() else {
            panic!()
        };
        model.update(Event::PatchSearched(id, None));
        assert_eq!(model.patch, PatchState::NoneFound);
        assert!(model.banner.is_none(), "nothing nags");
        assert!(model.can_start());
        let pick = model.update(Event::Click(Control::PatchAdd));
        assert_eq!(pick, vec![Effect::Pick(Pick::Patch)]);
        let check = model.update(Event::Picked(Pick::Patch, Some("/x/p.exe".into())));
        let Effect::CheckPatch(id, _) = check[0].clone() else {
            panic!()
        };
        assert!(!model.can_start(), "waits while the patch is read");
        model.update(Event::PatchChecked(id, Ok(patch("1.3"))));
        assert_eq!(
            model.chosen_patch().map(|p| p.version.as_str()),
            Some("1.3")
        );
    }

    #[test]
    fn a_patch_that_cannot_be_used_says_so_in_its_own_row_and_keeps_the_game() {
        let mut model = model();
        ready(&mut model, info(Kind::Iso, "1.0", 2 << 30));
        model.patch = PatchState::NoneFound;
        let check = model.update(Event::Dropped("/x/setup.exe".into()));
        let Effect::CheckPatch(id, _) = check[0].clone() else {
            panic!("an exe dropped beside a game is a patch: {check:?}")
        };
        model.update(Event::PatchChecked(id, Err("Not a patch.".into())));
        assert!(matches!(model.patch, PatchState::Problem { .. }));
        assert!(model.ready_source().is_some());
        assert!(model.can_start());
        assert!(model.enabled(Control::PatchAdd));
    }

    #[test]
    fn a_rejected_pick_shows_why_inline_and_offers_the_safe_alternative() {
        let mut model = model();
        let effects = model.update(Event::Dropped("/games/mtpatch1_4.exe".into()));
        let Effect::Inspect(id, _) = effects[0].clone() else {
            panic!()
        };
        model.update(Event::Inspected(
            id,
            Err(Rejection {
                message: "That is a patch.".into(),
                alternative: Some("/games/MonopolyTycoon.iso".into()),
            }),
        ));
        assert!(matches!(model.source, SourceState::Rejected { .. }));
        assert!(!model.can_start());
        assert!(model.enabled(Control::UseAlternative));
        let effects = model.update(Event::Click(Control::UseAlternative));
        assert!(
            matches!(effects.as_slice(), [Effect::Inspect(_, p)] if p.ends_with("MonopolyTycoon.iso"))
        );
    }

    #[test]
    fn too_little_room_blocks_the_main_button_until_there_is_enough() {
        let mut model = model();
        model.destination.free = Some(1 << 30);
        ready(&mut model, info(Kind::Iso, "1.4", 4 << 30));
        assert!(model.space_short());
        assert!(!model.can_start());
        model.update(Event::Space(model.destination.path.clone(), Some(40 << 30)));
        assert!(model.can_start());
        // An answer for another folder is not about this one.
        model.update(Event::Space("/elsewhere".into(), Some(1)));
        assert!(model.can_start());
    }

    #[test]
    fn a_patched_disc_needs_room_for_two_copies() {
        let mut model = model();
        ready(&mut model, info(Kind::Iso, "1.0", 4 << 30));
        let single = model.space_needed();
        model.patch = PatchState::Found {
            info: patch("1.4"),
            enabled: true,
        };
        assert!(model.space_needed() > single + (3 << 30));
    }

    #[test]
    fn starting_switches_to_progress_and_sends_the_decision_once() {
        let mut model = model();
        ready(&mut model, info(Kind::Iso, "1.4", 2 << 30));
        let effects = model.update(Event::Enter);
        assert!(matches!(
            effects.as_slice(),
            [Effect::Send(FromWindow::Install {
                destination: Some(_),
                patch: None,
                ..
            })]
        ));
        assert_eq!(model.screen, Screen::Working);
        assert!(model.animating());
        // A second Enter or a click on the old button does nothing now.
        assert!(model.update(Event::Enter).is_empty());
        assert!(model.update(Event::Click(Control::Primary)).is_empty());
        assert!(model.update(Event::Click(Control::ChooseIso)).is_empty());
        assert!(model.enabled(Control::Cancel));
    }

    /// A disc in several languages, as reading it reports it.
    fn several_languages() -> SourceInfo {
        SourceInfo {
            locale: "gb".into(),
            locales: ["gb", "f", "ger", "hol", "spa"].map(String::from).to_vec(),
            ..info(Kind::Iso, "1.0", 2 << 30)
        }
    }

    #[test]
    fn a_copy_in_several_languages_switches_in_place_and_sends_the_one_shown() {
        let mut model = model();
        settled(&mut model, several_languages());
        assert!(model.enabled(Control::Language));
        assert_eq!(model.ready_source().unwrap().locale, "gb", "English first");
        // Each press moves to the next language and asks nothing of anyone.
        for expected in ["f", "ger", "hol", "spa", "gb", "f"] {
            assert!(model.update(Event::Click(Control::Language)).is_empty());
            assert_eq!(model.ready_source().unwrap().locale, expected);
            assert!(model.can_start() && !model.picking);
            assert_eq!(model.screen, Screen::Form);
        }
        let effects = model.update(Event::Enter);
        assert!(matches!(
            effects.as_slice(),
            [Effect::Send(FromWindow::Install { locale: Some(code), .. })] if code == "f"
        ));
        // Nothing changes once the copy has started.
        assert!(!model.enabled(Control::Language));
        assert!(model.update(Event::Click(Control::Language)).is_empty());
    }

    #[test]
    fn a_copy_in_one_language_has_nothing_to_switch() {
        let mut model = model();
        settled(&mut model, info(Kind::Iso, "1.0", 2 << 30));
        assert!(!model.enabled(Control::Language));
        assert!(model.update(Event::Click(Control::Language)).is_empty());
        assert_eq!(model.ready_source().unwrap().locale, "usa");
        let effects = model.update(Event::Enter);
        assert!(matches!(
            effects.as_slice(),
            [Effect::Send(FromWindow::Install { locale: Some(code), .. })] if code == "usa"
        ));
        // A copy whose language is unknown sends none: setup keeps its own.
        let mut unknown = self::model();
        let mut source = info(Kind::Installed, "1.4", 0);
        source.locale.clear();
        source.locales.clear();
        settled(&mut unknown, source);
        assert!(!unknown.enabled(Control::Language));
        assert!(matches!(
            unknown.update(Event::Enter).as_slice(),
            [Effect::Send(FromWindow::Install { locale: None, .. })]
        ));
    }

    #[test]
    fn the_language_waits_while_a_chooser_is_open_and_resets_with_a_new_game() {
        let mut model = model();
        settled(&mut model, several_languages());
        model.update(Event::Click(Control::Language));
        assert_eq!(model.ready_source().unwrap().locale, "f");
        model.update(Event::Click(Control::ChooseIso));
        assert!(model.picking && !model.enabled(Control::Language));
        assert!(model.update(Event::Click(Control::Language)).is_empty());
        model.update(Event::Picked(Pick::Iso, None));
        assert!(model.enabled(Control::Language));
        // Another game starts from its own first language.
        settled(&mut model, several_languages());
        assert_eq!(model.ready_source().unwrap().locale, "gb");
    }

    #[test]
    fn an_installed_game_plays_without_a_destination() {
        let mut model = model();
        ready(&mut model, info(Kind::Installed, "1.4", 0));
        let effects = model.update(Event::Click(Control::Primary));
        assert!(matches!(
            effects.as_slice(),
            [Effect::Send(FromWindow::Install {
                destination: None,
                patch: None,
                ..
            })]
        ));
    }

    #[test]
    fn progress_messages_fill_the_bar_and_a_problem_returns_to_the_form_with_words() {
        let mut model = model();
        ready(&mut model, info(Kind::Iso, "1.4", 2 << 30));
        model.update(Event::Enter);
        model.update(Event::Setup(ToWindow::Phase {
            text: "Checking the game files".into(),
        }));
        assert_eq!(model.working.fraction, None);
        model.update(Event::Setup(ToWindow::Progress {
            done: 50,
            total: 200,
            file: "max/archive.bin".into(),
        }));
        assert_eq!(model.working.fraction, Some(0.25));
        model.update(Event::Setup(ToWindow::Problem {
            text: "The disk is full.".into(),
        }));
        assert_eq!(model.screen, Screen::Form);
        assert_eq!(model.banner.as_deref(), Some("The disk is full."));
        assert!(model.ready_source().is_some(), "the choice survives");
        assert!(model.can_start(), "and the person can try again");
        assert_eq!(
            model.update(Event::Setup(ToWindow::Close)),
            vec![Effect::Exit]
        );
    }

    #[test]
    fn escape_and_closing_cancel_setup_and_enter_waits_for_a_ready_game() {
        for event in [
            Event::Escape,
            Event::CloseRequested,
            Event::Click(Control::Cancel),
        ] {
            let mut model = model();
            assert_eq!(
                model.update(event),
                vec![Effect::Send(FromWindow::Cancel), Effect::Exit]
            );
        }
        let mut model = model();
        assert!(model.update(Event::Enter).is_empty());
    }

    #[test]
    fn dropping_files_highlights_while_over_and_uses_the_file_when_let_go() {
        let mut model = model();
        model.update(Event::DragOver(true));
        assert!(model.drag_over);
        model.update(Event::DragOver(false));
        assert!(!model.drag_over);
        model.update(Event::DragOver(true));
        let effects = model.update(Event::Dropped("/games/Game Folder".into()));
        assert!(!model.drag_over);
        assert!(matches!(effects.as_slice(), [Effect::Inspect(..)]));
    }

    #[test]
    fn drops_are_ignored_while_a_chooser_is_open_or_the_copy_runs() {
        let mut model = model();
        model.update(Event::Click(Control::ChooseIso));
        assert!(model.picking);
        assert!(model.update(Event::Dropped("/a.iso".into())).is_empty());
        model.update(Event::Picked(Pick::Iso, None));
        assert!(!model.picking);
        ready(&mut model, info(Kind::Iso, "1.4", 1 << 30));
        model.update(Event::Enter);
        assert!(model.update(Event::Dropped("/a.iso".into())).is_empty());
        assert!(!model.drag_over);
        model.update(Event::DragOver(true));
        assert!(!model.drag_over);
    }

    #[test]
    fn a_game_found_on_this_computer_fills_an_empty_window_only() {
        let mut model = model();
        let effects = model.update(Event::Found(Some("/Games/Monopoly Tycoon".into())));
        let Effect::Inspect(id, _) = effects[0].clone() else {
            panic!()
        };
        model.update(Event::Inspected(id, Ok(info(Kind::Installed, "1.4", 0))));
        assert!(matches!(
            model.source,
            SourceState::Ready { found: true, .. }
        ));
        // Never replaces what the person already chose.
        assert!(model.update(Event::Found(Some("/other".into()))).is_empty());
        let mut chosen = Model::new("/d".into());
        chosen.update(Event::Dropped("/mine.iso".into()));
        assert!(
            chosen
                .update(Event::Found(Some("/other".into())))
                .is_empty()
        );
    }

    #[test]
    fn choosing_a_destination_checks_its_disk() {
        let mut model = model();
        ready(&mut model, info(Kind::Iso, "1.4", 1 << 30));
        model.update(Event::Click(Control::DestinationChange));
        let effects = model.update(Event::Picked(Pick::Destination, Some("/mnt/big".into())));
        assert_eq!(effects, vec![Effect::CheckSpace("/mnt/big".into())]);
        assert_eq!(model.destination.free, None);
        model.update(Event::Space("/mnt/big".into(), Some(500 << 30)));
        assert_eq!(model.destination.free, Some(500 << 30));
    }

    #[test]
    fn a_patch_without_a_game_asks_for_the_game_first() {
        let mut model = model();
        model.update(Event::Picked(Pick::Patch, Some("/p.exe".into())));
        assert!(model.banner.is_some());
    }

    #[test]
    fn a_chooser_that_failed_to_open_says_so_and_frees_the_controls() {
        let mut model = model();
        model.update(Event::Click(Control::ChooseFolder));
        model.update(Event::PickFailed);
        assert!(!model.picking);
        assert_eq!(
            model.banner.as_deref(),
            Some(super::super::copy::PICKER_FAILED)
        );
        assert!(
            model.enabled(Control::ChooseFolder),
            "it can be tried again"
        );
    }

    #[test]
    fn where_drops_cannot_arrive_a_failed_chooser_points_to_another_way_not_to_a_drop() {
        let mut model = model();
        model.drops = false;
        model.update(Event::Click(Control::ChooseIso));
        assert!(model.picking);
        model.update(Event::PickFailed);
        assert!(!model.picking);
        let banner = model.banner.clone().unwrap();
        assert_eq!(banner, super::super::copy::PICKER_FAILED_NO_DROP);
        assert!(!banner.contains("drop"), "{banner}");
        assert!(banner.contains("zenity") && banner.contains("--setup"));
        // Nothing is stuck: the person can try again, or cancel.
        assert!(model.enabled(Control::ChooseIso) && model.enabled(Control::Cancel));
        // Choosing a new source clears it, as it does for any other banner.
        model.update(Event::Click(Control::ChooseFolder));
        assert!(model.banner.is_none());
    }

    #[test]
    fn a_choice_that_could_not_be_sent_returns_to_the_form_with_the_game_still_chosen() {
        let mut model = model();
        ready(&mut model, info(Kind::Installed, "1.4", 0));
        let start = model.update(Event::Enter);
        assert!(matches!(start.as_slice(), [Effect::Send(_)]));
        assert_eq!(model.screen, Screen::Working);
        model.update(Event::SendFailed);
        assert_eq!(model.screen, Screen::Form);
        assert_eq!(
            model.banner.as_deref(),
            Some(super::super::copy::SEND_FAILED)
        );
        assert!(model.ready_source().is_some() && model.can_start());
    }
}
