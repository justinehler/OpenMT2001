//! Puts the setup window behind the same `Dialogs` the rest of setup already
//! uses. The window answers the questions that used to be a chain of alerts
//! (which game, which patch, where to copy, how it is going); everything
//! else, and everything when no window can be opened, goes to the classic
//! dialogs untouched.
use super::{
    inspect::inline_words,
    protocol::{FromWindow, ToWindow},
    session::{Link, Poll},
};
use crate::player_config::{
    Config, GamePaths,
    disc::{self, Progress},
    native::{
        Backend, CopyOffer, Dialogs, NativeDialogs, Offer, PatchChoice, cancel, destination,
        found::FoundSource, language_choice,
    },
    patch_overlay::{OverlayPlan, StagedOverlay},
    setup_report::SetupReport,
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// What the person decided in the window, beyond which game.
struct Decision {
    patch: Option<PathBuf>,
    destination: Option<PathBuf>,
    /// The language folder name chosen in the window.
    locale: Option<String>,
}

enum Window {
    /// Not needed yet: a normal launch with saved files never shows it.
    Unopened,
    Open(Box<dyn Link>),
    /// Could not be shown: the classic dialogs carry on.
    Unavailable,
}

pub(in crate::player_config::native) struct Adaptive<'a, B: Backend> {
    classic: NativeDialogs<'a, B>,
    opener: Box<dyn FnMut() -> Result<Box<dyn Link>, String> + 'a>,
    window: Window,
    decision: Option<Decision>,
    cancelled: bool,
    last_progress: Instant,
}

/// How often a copy tells the window how far it is.
const PROGRESS_EVERY: Duration = Duration::from_millis(60);

impl<'a, B: Backend> Adaptive<'a, B> {
    pub fn new(
        classic: NativeDialogs<'a, B>,
        opener: impl FnMut() -> Result<Box<dyn Link>, String> + 'a,
    ) -> Self {
        Self {
            classic,
            opener: Box::new(opener),
            window: Window::Unopened,
            decision: None,
            cancelled: false,
            last_progress: Instant::now() - PROGRESS_EVERY,
        }
    }

    fn is_open(&self) -> bool {
        matches!(self.window, Window::Open(_))
    }
    /// The window, opened now if it has not been tried yet.
    fn link(&mut self) -> Option<&mut dyn Link> {
        if matches!(self.window, Window::Unopened) {
            self.window = match (self.opener)() {
                Ok(link) => {
                    self.classic.launch.opened_picker();
                    Window::Open(link)
                }
                Err(reason) => {
                    eprintln!("{reason}");
                    Window::Unavailable
                }
            };
        }
        match &mut self.window {
            Window::Open(link) => Some(link.as_mut()),
            _ => None,
        }
    }
    fn say(&mut self, message: ToWindow) -> bool {
        match &mut self.window {
            Window::Open(link) => link.send(&message),
            _ => false,
        }
    }
    /// The next message that matters, logging the technical ones on the way.
    /// `Some(None)` when nothing is waiting, `None` when the window is gone.
    fn next_message(&mut self, wait: Duration) -> Option<Option<FromWindow>> {
        loop {
            let Window::Open(link) = &mut self.window else {
                return None;
            };
            match link.poll(wait) {
                Poll::Message(FromWindow::Log { text }) => self.classic.technical(&text),
                Poll::Message(message) => return Some(Some(message)),
                Poll::Idle => return Some(None),
                Poll::Gone => return None,
            }
        }
    }

    /// Whether the person has cancelled, asked without waiting. Setup checks
    /// at every step it takes while the window is open, so a Cancel pressed
    /// while nothing is copying (an installed game being checked, the report
    /// being written) ends setup before anything is saved, just as one
    /// pressed during a copy does. A window that has gone counts as a cancel:
    /// nobody is left to confirm what would be saved.
    fn cancel_requested(&mut self) -> bool {
        if !self.is_open() {
            return self.cancelled;
        }
        while !self.cancelled {
            match self.next_message(Duration::ZERO) {
                None | Some(Some(FromWindow::Cancel)) => self.cancelled = true,
                Some(Some(_)) => {}
                Some(None) => break,
            }
        }
        self.cancelled
    }

    /// A copy's progress to the window; `false` when the person cancelled or
    /// the window closed, which stops the copy.
    fn report(&mut self, progress: &Progress) -> bool {
        if self.last_progress.elapsed() >= PROGRESS_EVERY
            || progress.completed_bytes == progress.total_bytes
        {
            self.last_progress = Instant::now();
            self.say(ToWindow::Progress {
                done: progress.completed_bytes,
                total: progress.total_bytes,
                file: progress
                    .path
                    .to_string_lossy()
                    .replace(['\n', '\r', '\t'], " "),
            });
        }
        loop {
            match self.next_message(Duration::ZERO) {
                None => return false,
                Some(Some(FromWindow::Cancel)) => {
                    self.cancelled = true;
                    return false;
                }
                Some(Some(_)) => {}
                Some(None) => break,
            }
        }
        !self.cancelled
    }

    /// Closes the window and gives the result back. A cancel the person
    /// chose is not explained with an alert: they just did it. A Cancel that
    /// came in after the last step setup could still stop at (the steps
    /// check as they go) also ends setup without starting the game.
    pub fn finish(
        mut self,
        result: Result<Option<GamePaths>, String>,
    ) -> Result<Option<GamePaths>, String> {
        let cancelled = self.cancel_requested();
        let used = self.is_open();
        if used {
            self.say(ToWindow::Close);
        }
        // Closing waits for the window to end, so do it before the result is used.
        self.window = Window::Unavailable;
        if used {
            return match self.classic.backend.take_failure() {
                Some(error) => Err(error),
                None if cancelled => result.map(|_| None),
                None => result,
            };
        }
        cancel::complete(result, &mut self.classic.backend)
    }
}

impl<B: Backend> Dialogs for Adaptive<'_, B> {
    fn storage_info(
        &mut self,
        file: &Path,
        paths: &GamePaths,
        report: &SetupReport,
        config: &Config,
    ) {
        self.classic.storage_info(file, paths, report, config);
    }
    fn working(&mut self, message: &str) -> Option<disc::progress::ProgressWindow> {
        if self.is_open() {
            eprintln!("{message}");
            // The next question after this step, `final_report`, is where a
            // Cancel noticed here stops setup; nothing is saved before it.
            self.cancel_requested();
            self.say(ToWindow::Phase {
                text: format!("{message}..."),
            });
            return None;
        }
        self.classic.working(message)
    }
    fn configuration_warning(&mut self, message: &str) {
        if self.is_open() {
            eprintln!("{message}");
        } else {
            self.classic.configuration_warning(message);
        }
    }
    fn found_source(&mut self) -> FoundSource {
        // The window looks for an installed game itself, off to the side.
        if self.link().is_some() {
            FoundSource::Chooser
        } else {
            self.classic.found_source()
        }
    }
    fn pick_folder(&mut self) -> Option<PathBuf> {
        if self.link().is_none() {
            return self.classic.pick_folder();
        }
        loop {
            match self.next_message(Duration::from_millis(100)) {
                None => return None,
                Some(None) => {}
                Some(Some(FromWindow::Install {
                    source,
                    patch,
                    destination,
                    locale,
                })) => {
                    self.decision = Some(Decision {
                        patch,
                        destination,
                        locale,
                    });
                    return Some(source);
                }
                Some(Some(FromWindow::Cancel)) => {
                    self.cancelled = true;
                    return None;
                }
                Some(Some(_)) => {}
            }
        }
    }
    fn choose_language(&mut self, paths: &mut GamePaths) -> Result<bool, String> {
        if self.is_open() {
            // The language chosen in the window, when the copy has it; else
            // the copy's own, which is the one setup found first.
            let chosen = self
                .decision
                .as_ref()
                .and_then(|decision| decision.locale.as_deref())
                .and_then(|code| language_choice(paths, code));
            if let Some(folder) = chosen {
                paths.language = folder;
            }
            return Ok(true);
        }
        self.classic.choose_language(paths)
    }
    fn retry(&mut self, message: &str) -> bool {
        if self.link().is_none() {
            return self.classic.retry(message);
        }
        let said = self.say(ToWindow::Problem {
            text: inline_words(message),
        });
        said && !self.cancelled
    }
    fn technical(&mut self, detail: &str) {
        self.classic.technical(detail);
    }
    fn offer(&mut self, message: &str, alternative: &Path) -> Offer {
        if self.link().is_none() {
            return self.classic.offer(message, alternative);
        }
        // The window already offers what sits beside a rejected pick.
        if self.retry(message) {
            Offer::Choose
        } else {
            Offer::Cancel
        }
    }
    fn patch_problem(&mut self, message: &str, source: &str) -> PatchChoice {
        if !self.is_open() {
            return self.classic.patch_problem(message, source);
        }
        self.say(ToWindow::Problem {
            text: inline_words(message),
        });
        PatchChoice::Restart
    }
    fn pick_patch(&mut self, source: &str) -> PatchChoice {
        if !self.is_open() {
            return self.classic.pick_patch(source);
        }
        match self
            .decision
            .as_mut()
            .and_then(|decision| decision.patch.take())
        {
            Some(patch) => PatchChoice::File(patch),
            None => PatchChoice::Skip,
        }
    }
    fn extract_patch(&mut self, plan: &OverlayPlan, data: &Path) -> Result<StagedOverlay, String> {
        if !self.is_open() {
            return self.classic.extract_patch(plan, data);
        }
        plan.extract(data, disc::available_space, |progress| {
            self.report(&progress)
        })
    }
    fn continue_version(&mut self, message: &str) -> bool {
        if self.is_open() {
            eprintln!("{message}");
            return true;
        }
        self.classic.continue_version(message)
    }
    fn final_report(&mut self, message: &str, warning: bool) -> bool {
        if self.is_open() {
            // The window has shown the game and its version; the full report
            // is saved with the settings and is one command away. This is the
            // last question before anything is saved, so a Cancel pressed
            // while no copy was running is honoured here.
            eprintln!("{message}");
            return !self.cancel_requested();
        }
        self.classic.final_report(message, warning)
    }
    fn confirm_disc(&mut self, message: &str) -> bool {
        if self.is_open() {
            eprintln!("{message}");
            return true;
        }
        self.classic.confirm_disc(message)
    }
    fn extract_disc(
        &mut self,
        plan: &disc::DiscPlan,
        data: &Path,
    ) -> Result<disc::StagedGame, String> {
        if !self.is_open() {
            return self.classic.extract_disc(plan, data);
        }
        plan.extract(data, disc::available_space, |progress| {
            self.report(&progress)
        })
    }
    fn data_destination(&mut self, default: &Path, bytes: u64) -> Result<Option<PathBuf>, String> {
        self.classic.data_destination(default, bytes)
    }
    fn offers_patch(&self, version: &str) -> bool {
        self.is_open() || self.classic.offers_patch(version)
    }
    fn copy_place(
        &mut self,
        default: &Path,
        bytes: u64,
        copy: &CopyOffer,
    ) -> Result<Option<PathBuf>, String> {
        if !self.is_open() {
            return self.classic.copy_place(default, bytes, copy);
        }
        let folder = self
            .decision
            .as_ref()
            .and_then(|decision| decision.destination.clone())
            .unwrap_or_else(|| default.to_owned());
        // Room and write access are checked here, once, in the person's own
        // words if they fail; the window never asks a second time.
        destination::check(&folder, bytes)?;
        Ok(Some(folder))
    }
    fn publish_config(&mut self, config: &Config, file: &Path) -> Result<(), String> {
        // The settings are the point of no return: one more look for a Cancel
        // right before they are written. Setup ends as a cancelled copy does.
        if self.cancel_requested() {
            return Err(cancel::EXTRACTION_CANCELLED.into());
        }
        self.classic.publish_config(config, file)
    }
    fn save_config(&self) -> bool {
        self.classic.save_config()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player_config::native::{Console, Launch, backend::tests::FakeBackend};
    use std::{cell::RefCell, collections::VecDeque, rc::Rc};

    /// A window that says what it is told to say and records what it hears.
    #[derive(Default)]
    struct Script {
        incoming: VecDeque<FromWindow>,
        heard: Vec<ToWindow>,
        gone: bool,
    }
    struct FakeLink(Rc<RefCell<Script>>);
    impl Link for FakeLink {
        fn poll(&mut self, _: Duration) -> Poll {
            let mut script = self.0.borrow_mut();
            match script.incoming.pop_front() {
                Some(message) => Poll::Message(message),
                None if script.gone => Poll::Gone,
                None => Poll::Idle,
            }
        }
        fn send(&mut self, message: &ToWindow) -> bool {
            let mut script = self.0.borrow_mut();
            script.heard.push(message.clone());
            !script.gone
        }
    }
    fn launch() -> Launch {
        Launch::new(
            false,
            false,
            Console::Other {
                stderr_is_terminal: false,
            },
        )
    }
    fn install(source: &str, patch: Option<&str>, destination: Option<&str>) -> FromWindow {
        FromWindow::Install {
            source: source.into(),
            patch: patch.map(Into::into),
            destination: destination.map(Into::into),
            locale: None,
        }
    }

    impl<B: Backend> Adaptive<'_, B> {
        /// The person chose an installed game in the window.
        fn pick_folder_from(&mut self, script: &Rc<RefCell<Script>>) {
            script
                .borrow_mut()
                .incoming
                .push_front(install("/g", None, None));
            assert_eq!(self.pick_folder(), Some("/g".into()));
        }
    }

    macro_rules! adaptive {
        ($launch:ident, $script:ident, $backend:expr) => {{
            let classic = NativeDialogs {
                launch: &mut $launch,
                backend: $backend,
                selected_data: None,
                storage: None,
            };
            let script = $script.clone();
            Adaptive::new(classic, move || {
                Ok(Box::new(FakeLink(script.clone())) as Box<dyn Link>)
            })
        }};
    }

    #[test]
    fn the_first_question_opens_the_window_and_the_decision_comes_back_whole() {
        let script = Rc::new(RefCell::new(Script::default()));
        script.borrow_mut().incoming.push_back(install(
            "/games/Monopoly.iso",
            Some("/games/mtpatch1_4.exe"),
            Some("/data/mt"),
        ));
        let mut launch = launch();
        let mut ui = adaptive!(launch, script, FakeBackend::default());
        assert!(matches!(ui.found_source(), FoundSource::Chooser));
        assert_eq!(ui.pick_folder(), Some("/games/Monopoly.iso".into()));
        assert!(
            matches!(ui.pick_patch("x"), PatchChoice::File(p) if p.ends_with("mtpatch1_4.exe"))
        );
        // The patch is handed over once: a second question has none.
        assert!(matches!(ui.pick_patch("x"), PatchChoice::Skip));
        assert!(ui.classic.backend.messages.is_empty(), "no alert was shown");
        assert!(ui.classic.backend.pickers.is_empty());
        assert!(ui.classic.launch.picker_opened);
    }

    #[test]
    fn the_language_chosen_in_the_window_is_used_without_another_question() {
        let temp = tempfile::tempdir().unwrap();
        for code in ["gb", "hol"] {
            std::fs::create_dir_all(temp.path().join("language").join(code)).unwrap();
        }
        let detected = || GamePaths {
            assets: temp.path().into(),
            language: temp.path().join("language/gb"),
            ..GamePaths::default()
        };
        for (chosen, expected) in [
            (Some("HOL"), "hol"),
            // A language the copy does not have, or none: the copy's own.
            (Some("swe"), "gb"),
            (None, "gb"),
        ] {
            let script = Rc::new(RefCell::new(Script::default()));
            script.borrow_mut().incoming.push_back(FromWindow::Install {
                source: "/games/Monopoly.iso".into(),
                patch: None,
                destination: None,
                locale: chosen.map(str::to_owned),
            });
            let mut launch = launch();
            let mut ui = adaptive!(launch, script, FakeBackend::default());
            ui.pick_folder().unwrap();
            let mut paths = detected();
            assert!(ui.choose_language(&mut paths).unwrap());
            assert_eq!(
                paths.language,
                temp.path().join("language").join(expected),
                "{chosen:?}"
            );
            assert!(ui.classic.backend.messages.is_empty(), "no alert was shown");
        }
    }

    #[test]
    fn cancelling_in_the_window_ends_setup_without_an_alert() {
        let script = Rc::new(RefCell::new(Script::default()));
        script.borrow_mut().incoming.push_back(FromWindow::Cancel);
        let mut launch = launch();
        let mut ui = adaptive!(launch, script, FakeBackend::default());
        assert_eq!(ui.pick_folder(), None);
        let result = ui.finish(Ok(None));
        assert!(result.unwrap().is_none());
        assert!(script.borrow().heard.contains(&ToWindow::Close));
    }

    #[test]
    fn a_closed_window_ends_the_question_instead_of_waiting_forever() {
        let script = Rc::new(RefCell::new(Script::default()));
        script.borrow_mut().gone = true;
        let mut launch = launch();
        let mut ui = adaptive!(launch, script, FakeBackend::default());
        assert_eq!(ui.pick_folder(), None);
    }

    #[test]
    fn the_destination_is_the_one_in_the_window_and_is_checked_once_without_asking() {
        let script = Rc::new(RefCell::new(Script::default()));
        let temp = tempfile::tempdir().unwrap();
        let chosen = temp.path().join("chosen/game-data");
        script.borrow_mut().incoming.push_back(install(
            "/games/Monopoly.iso",
            None,
            Some(chosen.to_str().unwrap()),
        ));
        let mut launch = launch();
        let mut ui = adaptive!(launch, script, FakeBackend::default());
        ui.pick_folder().unwrap();
        let describe = |_: &Path| String::new();
        let copy = CopyOffer {
            describe: &describe,
            accept: "Copy game files",
            patch: false,
        };
        let place = ui
            .copy_place(&temp.path().join("default"), 1024, &copy)
            .unwrap();
        assert_eq!(place, Some(chosen));
        assert!(ui.classic.backend.messages.is_empty());
        // Not enough room: an error in plain words, which setup turns into
        // the banner, not an alert.
        let error = ui
            .copy_place(&temp.path().join("default"), u64::MAX / 2, &copy)
            .unwrap_err();
        assert!(error.contains("free"), "{error}");
    }

    #[test]
    fn working_text_and_progress_go_to_the_window_and_cancelling_stops_the_copy() {
        let script = Rc::new(RefCell::new(Script::default()));
        script
            .borrow_mut()
            .incoming
            .push_back(install("/g", None, None));
        let mut launch = launch();
        let mut ui = adaptive!(launch, script, FakeBackend::default());
        ui.pick_folder().unwrap();
        assert!(ui.working("Checking the copied game files").is_none());
        let progress = Progress {
            completed_bytes: 5,
            total_bytes: 10,
            path: "max/archive.bin".into(),
        };
        assert!(ui.report(&progress));
        {
            let heard = &script.borrow().heard;
            assert!(heard.contains(&ToWindow::Phase {
                text: "Checking the copied game files...".into()
            }));
            assert!(heard.contains(&ToWindow::Progress {
                done: 5,
                total: 10,
                file: "max/archive.bin".into()
            }));
        }
        script.borrow_mut().incoming.push_back(FromWindow::Cancel);
        assert!(!ui.report(&progress));
        assert!(ui.cancelled);
    }

    #[test]
    fn a_failure_returns_to_the_window_as_a_banner_in_one_line_of_words() {
        let script = Rc::new(RefCell::new(Script::default()));
        let mut launch = launch();
        let mut ui = adaptive!(launch, script, FakeBackend::default());
        assert!(ui.retry("You chose 'x.iso'.\n\nThe disk is full.\n\nFree some space."));
        assert_eq!(
            script.borrow().heard,
            vec![ToWindow::Problem {
                text: "The disk is full. Free some space.".into()
            }]
        );
        assert!(ui.classic.backend.messages.is_empty());
        assert!(matches!(
            ui.patch_problem("That patch cannot be used.", "src"),
            PatchChoice::Restart
        ));
    }

    #[test]
    fn without_a_window_every_question_is_the_classic_dialog() {
        let mut launch = launch();
        let script = Rc::new(RefCell::new(Script::default()));
        let classic = NativeDialogs {
            launch: &mut launch,
            backend: FakeBackend {
                replies: [crate::player_config::native::MessageDialogResult::Cancel].into(),
                ..Default::default()
            },
            selected_data: None,
            storage: None,
        };
        let mut ui = Adaptive::new(classic, || Err("No display.".to_owned()));
        assert_eq!(ui.pick_folder(), None);
        assert_eq!(
            ui.classic.backend.messages.len(),
            1,
            "the classic question was asked"
        );
        assert!(!ui.is_open());
        assert!(ui.choose_language(&mut GamePaths::default()).unwrap());
        drop(script);
    }

    #[test]
    fn a_cancel_pressed_while_nothing_copies_refuses_the_report_and_the_save() {
        let script = Rc::new(RefCell::new(Script::default()));
        {
            let mut script = script.borrow_mut();
            script.incoming.push_back(install("/g", None, None));
            script.incoming.push_back(FromWindow::Cancel);
        }
        let mut launch = launch();
        let mut ui = adaptive!(launch, script, FakeBackend::default());
        // The install decision is taken; no copy ever starts to notice the Cancel.
        assert_eq!(ui.pick_folder(), Some("/g".into()));
        assert!(!ui.final_report("Save setup and start?", false));
        assert!(ui.cancelled);
        // And the one write that would follow is refused, not made.
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("config/config.json");
        let error = ui.publish_config(&Config::default(), &file).unwrap_err();
        assert!(error.ends_with(cancel::EXTRACTION_CANCELLED), "{error}");
        assert!(!file.exists(), "no setup was published");
        // A cancel is quiet: no alert follows it.
        assert!(ui.finish(Ok(None)).unwrap().is_none());
        assert!(script.borrow().heard.contains(&ToWindow::Close));
    }

    #[test]
    fn each_step_looks_for_a_cancel_before_it_goes_on() {
        // The step just before the report.
        let script = Rc::new(RefCell::new(Script::default()));
        let mut launch = launch();
        let mut ui = adaptive!(launch, script, FakeBackend::default());
        ui.pick_folder_from(&script);
        script.borrow_mut().incoming.push_back(FromWindow::Cancel);
        assert!(ui.working("Checking game files before starting").is_none());
        assert!(ui.cancelled, "noticed at the step, acted on at the report");
        assert!(!ui.final_report("Save setup and start?", false));

        // The report was accepted; the Cancel comes before the write.
        let script = Rc::new(RefCell::new(Script::default()));
        let mut launch = self::launch();
        let mut ui = adaptive!(launch, script, FakeBackend::default());
        ui.pick_folder_from(&script);
        assert!(ui.final_report("Save setup and start?", false));
        script.borrow_mut().incoming.push_back(FromWindow::Cancel);
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("config.json");
        assert!(ui.publish_config(&Config::default(), &file).is_err());
        assert!(!file.exists());

        // Technical lines from the window do not hide a Cancel behind them.
        let script = Rc::new(RefCell::new(Script::default()));
        let mut launch = self::launch();
        let mut ui = adaptive!(launch, script, FakeBackend::default());
        ui.pick_folder_from(&script);
        {
            let mut script = script.borrow_mut();
            script.incoming.push_back(FromWindow::Log {
                text: "Reading 'x' stopped".into(),
            });
            script.incoming.push_back(FromWindow::Cancel);
        }
        assert!(!ui.final_report("Save setup and start?", false));
    }

    #[test]
    fn a_window_that_has_gone_is_a_cancel_and_a_late_cancel_does_not_start_the_game() {
        let script = Rc::new(RefCell::new(Script::default()));
        let mut launch = self::launch();
        let mut ui = adaptive!(launch, script, FakeBackend::default());
        ui.pick_folder_from(&script);
        script.borrow_mut().gone = true;
        assert!(!ui.final_report("Save setup and start?", false));

        // A Cancel after the last step: whatever setup ended with, the game
        // does not start behind the person's back.
        let script = Rc::new(RefCell::new(Script::default()));
        let mut launch = self::launch();
        let mut ui = adaptive!(launch, script, FakeBackend::default());
        ui.pick_folder_from(&script);
        script.borrow_mut().incoming.push_back(FromWindow::Cancel);
        assert!(ui.finish(Ok(Some(GamePaths::default()))).unwrap().is_none());
        // A real failure is still a failure.
        let script = Rc::new(RefCell::new(Script::default()));
        let mut launch = self::launch();
        let mut ui = adaptive!(launch, script, FakeBackend::default());
        ui.pick_folder_from(&script);
        script.borrow_mut().incoming.push_back(FromWindow::Cancel);
        assert_eq!(ui.finish(Err("disk".into())).unwrap_err(), "disk");
        // Without a Cancel the result is what setup decided.
        let script = Rc::new(RefCell::new(Script::default()));
        let mut launch = self::launch();
        let mut ui = adaptive!(launch, script, FakeBackend::default());
        ui.pick_folder_from(&script);
        assert!(ui.finish(Ok(Some(GamePaths::default()))).unwrap().is_some());
    }

    /// A whole first run on an installed game, which copies nothing. With the
    /// Cancel queued behind the install nothing is saved and nothing is
    /// cleaned up; the same run without it saves the setup.
    #[test]
    fn cancelling_a_setup_that_copies_nothing_saves_nothing_and_cleans_nothing() {
        let run = |cancel_after_install: bool| {
            let temp = tempfile::tempdir().unwrap();
            let game = crate::player_config::discovery::tests::tree(&temp.path().join("game"));
            let file = temp.path().join("config/config.json");
            // An earlier copy no settings name: only a saved setup removes it.
            let earlier = temp.path().join("config/game-data/disc-AbCd12");
            std::fs::create_dir_all(&earlier).unwrap();
            std::fs::write(earlier.join("mc.exe"), b"invented").unwrap();
            std::fs::write(
                earlier.join(crate::player_config::staging::MANAGED_MARKER),
                b"",
            )
            .unwrap();
            let script = Rc::new(RefCell::new(Script::default()));
            {
                let mut script = script.borrow_mut();
                script
                    .incoming
                    .push_back(install(game.assets.to_str().unwrap(), None, None));
                if cancel_after_install {
                    script.incoming.push_back(FromWindow::Cancel);
                }
            }
            let mut launch = launch();
            let mut ui = adaptive!(launch, script, FakeBackend::default());
            let result = crate::player_config::native::resolve_setup_at(
                true,
                &file,
                GamePaths::default(),
                &mut ui,
            );
            let result = ui.finish(result).unwrap();
            (result, file.exists(), earlier.exists())
        };
        let (result, saved, earlier_kept) = run(true);
        assert!(result.is_none(), "setup ended without starting the game");
        assert!(!saved, "no settings were written");
        assert!(earlier_kept, "no earlier copy was cleaned up");
        let (result, saved, earlier_kept) = run(false);
        assert!(
            result.is_some() && saved,
            "the same run without a Cancel saves"
        );
        assert!(!earlier_kept, "a saved setup clears the earlier copy away");
    }

    #[test]
    fn a_launch_that_never_needed_the_window_never_opens_one() {
        let script = Rc::new(RefCell::new(Script::default()));
        let mut launch = launch();
        let mut ui = adaptive!(launch, script, FakeBackend::default());
        assert!(ui.working("Checking game files").is_none());
        assert!(!ui.is_open());
        assert!(script.borrow().heard.is_empty());
    }
}
