//! The real dialog sequence of the setup flow, answered through a fake system
//! backend: which questions a newcomer sees for a disc image with a patch, and
//! what each Cancel, No or close leaves behind. The same fake answers are what
//! the Windows (rfd) backend maps its buttons to, so the Windows cancel paths
//! are covered here as far as they can be without Windows.
use super::*;
use backend::tests::FakeBackend;

/// `NativeDialogs` with the two steps that need a progress window left at
/// their plain defaults, which copy the files without opening one.
struct Flow<'a>(NativeDialogs<'a, FakeBackend>);
impl Dialogs for Flow<'_> {
    fn storage_info(
        &mut self,
        file: &Path,
        paths: &GamePaths,
        report: &SetupReport,
        config: &Config,
    ) {
        self.0.storage_info(file, paths, report, config)
    }
    fn working(&mut self, message: &str) -> Option<super::super::disc::progress::ProgressWindow> {
        self.0.working(message)
    }
    fn configuration_warning(&mut self, message: &str) {
        self.0.configuration_warning(message)
    }
    fn pick_folder(&mut self) -> Option<PathBuf> {
        self.0.pick_folder()
    }
    fn choose_language(&mut self, paths: &mut GamePaths) -> Result<bool, String> {
        self.0.choose_language(paths)
    }
    fn retry(&mut self, message: &str) -> bool {
        self.0.retry(message)
    }
    fn retry_patch(&mut self, message: &str) -> bool {
        self.0.retry_patch(message)
    }
    fn patch_problem(&mut self, message: &str, source: &str) -> PatchChoice {
        self.0.patch_problem(message, source)
    }
    fn technical(&mut self, detail: &str) {
        self.0.technical(detail)
    }
    fn offer(&mut self, message: &str, alternative: &Path) -> Offer {
        self.0.offer(message, alternative)
    }
    fn pick_patch(&mut self, source: &str) -> PatchChoice {
        self.0.pick_patch(source)
    }
    fn continue_version(&mut self, message: &str) -> bool {
        self.0.continue_version(message)
    }
    fn final_report(&mut self, message: &str, warning: bool) -> bool {
        self.0.final_report(message, warning)
    }
    fn confirm_disc(&mut self, message: &str) -> bool {
        self.0.confirm_disc(message)
    }
    fn data_destination(&mut self, default: &Path, bytes: u64) -> Result<Option<PathBuf>, String> {
        self.0.data_destination(default, bytes)
    }
    fn offers_patch(&self, version: &str) -> bool {
        self.0.offers_patch(version)
    }
    fn copy_place(
        &mut self,
        default: &Path,
        bytes: u64,
        copy: &CopyOffer,
    ) -> Result<Option<PathBuf>, String> {
        self.0.copy_place(default, bytes, copy)
    }
}

use MessageDialogResult as Reply;
const FIRST: Reply = Reply::Yes;
const SECOND: Reply = Reply::No;

struct Scene {
    scratch: crate::fixtures::ScratchDirectory,
    iso: PathBuf,
    patch: PathBuf,
}
impl Scene {
    fn new(name: &str) -> Self {
        let scratch = crate::fixtures::ScratchDirectory::new(name);
        let source = scratch.0.join("source");
        super::super::disc::tests::synthetic(&source);
        let iso = scratch.0.join("disc.iso");
        super::super::disc::tests::synthetic_iso(&source, &iso);
        let patch = scratch.0.join("patch.exe");
        crate::patch::tests::synthetic_patch(&patch);
        Self {
            scratch,
            iso,
            patch,
        }
    }
    fn config(&self) -> PathBuf {
        self.scratch.0.join("config/config.json")
    }
    fn data(&self) -> PathBuf {
        self.scratch.0.join("data")
    }
    /// Runs setup with these answers; returns the titles of every message
    /// dialog shown, in order, and the result.
    fn run(
        &self,
        replies: Vec<Reply>,
        picks: Vec<Option<PathBuf>>,
    ) -> (Vec<String>, Result<Option<GamePaths>, String>, FakeBackend) {
        let mut launch = Launch::new(
            false,
            false,
            Console::Other {
                stderr_is_terminal: false,
            },
        );
        let mut flow = Flow(NativeDialogs {
            launch: &mut launch,
            selected_data: None,
            storage: None,
            backend: FakeBackend {
                replies: replies.into(),
                picks: picks.into(),
                ..Default::default()
            },
        });
        let data = self.data();
        let result = resolve_setup_with_data(
            true,
            &self.config(),
            GamePaths {
                assets: self.scratch.0.join("missing"),
                ..GamePaths::default()
            },
            &mut flow,
            || Ok(data.clone()),
        );
        let backend = flow.0.backend;
        let titles = backend.messages.iter().map(|m| m.title.clone()).collect();
        (titles, result, backend)
    }
    /// What setup left on disk: the settings file and the files in the data folder.
    fn residue(&self) -> (bool, usize) {
        let files = std::fs::read_dir(self.data()).map_or(0, |entries| entries.count());
        (self.config().exists(), files)
    }
}

/// Answers for a disc image with a patch, in the order the questions come.
fn iso_with_patch(scene: &Scene) -> (Vec<Reply>, Vec<Option<PathBuf>>) {
    (
        vec![
            SECOND,    // source question: ISO file
            FIRST,     // storage and copy: Copy game files
            FIRST,     // patch offer: Choose patch
            Reply::Ok, // patched copy: Continue
            FIRST,     // report: Start game
        ],
        vec![Some(scene.iso.clone()), Some(scene.patch.clone())],
    )
}

#[test]
fn an_iso_with_a_patch_is_five_questions_and_the_storage_place_is_asked_once() {
    let scene = Scene::new("SETUP_SEQUENCE_ISO_PATCH");
    let (replies, picks) = iso_with_patch(&scene);
    let (titles, result, backend) = scene.run(replies, picks);
    let paths = result.unwrap().expect("setup finished");
    paths.validate().unwrap();
    assert_eq!(
        titles,
        [
            "OpenMT2001 setup",
            "OpenMT2001 game storage",
            "OpenMT2001 optional patch",
            "OpenMT2001 setup",
            "OpenMT2001 setup report",
        ]
    );
    // One question settles the place and the copy: it names the files, the
    // folder and the disk space, and its first button starts the copy.
    let storage = &backend.messages[1];
    for text in [
        "copy the game from",
        "disc.iso",
        "files",
        "MB",
        "free",
        "stay unchanged",
    ] {
        assert!(
            storage.description.contains(text),
            "{text}: {}",
            storage.description
        );
    }
    assert!(!storage.description.contains("engine folder"));
    assert!(matches!(
        &storage.buttons,
        MessageButtons::YesNoCancelCustom(first, _, cancel)
            if first == "Copy game files" && cancel == "Cancel setup"
    ));
    // The patched copy goes where the first copy went, and says so.
    let patch = &backend.messages[3];
    assert!(patch.description.contains("separate patched copy"));
    assert!(patch.description.contains("data"), "{}", patch.description);
    assert!(matches!(patch.buttons, MessageButtons::OkCancel));
    assert_eq!(
        backend
            .pickers
            .iter()
            .map(|(p, folder)| (p.title.as_str(), *folder))
            .collect::<Vec<_>>(),
        [
            ("Choose an ISO image of your original game disc", false),
            (
                "Choose your patch file: version 1.2, 1.3 or 1.4 (it will not be run)",
                false
            ),
        ]
    );
    assert!(backend.replies.is_empty() && backend.picks.is_empty());
}

#[test]
fn skipping_the_patch_is_four_questions() {
    let scene = Scene::new("SETUP_SEQUENCE_ISO_ONLY");
    let (titles, result, _) = scene.run(
        vec![SECOND, FIRST, SECOND, FIRST],
        vec![Some(scene.iso.clone())],
    );
    assert!(result.unwrap().is_some());
    assert_eq!(
        titles,
        [
            "OpenMT2001 setup",
            "OpenMT2001 game storage",
            "OpenMT2001 optional patch",
            "OpenMT2001 setup report"
        ]
    );
}

#[test]
fn a_patched_copy_asks_for_a_new_place_only_when_the_first_one_cannot_hold_it() {
    let scene = Scene::new("SETUP_SEQUENCE_PATCH_PLACE");
    let mut launch = Launch::new(
        false,
        false,
        Console::Other {
            stderr_is_terminal: false,
        },
    );
    let mut ui = NativeDialogs {
        launch: &mut launch,
        selected_data: Some(scene.data()),
        storage: None,
        backend: FakeBackend {
            replies: [Reply::Ok, Reply::Cancel].into(),
            ..Default::default()
        },
    };
    let describe = |folder: &Path| format!("A copy in {}", folder.display());
    let copy = CopyOffer {
        describe: &describe,
        accept: "Make patched copy",
        patch: true,
    };
    // The remembered place has room: only the size is confirmed.
    assert_eq!(
        ui.copy_place(&scene.scratch.0.join("default"), 1000, &copy)
            .unwrap(),
        Some(scene.data())
    );
    assert_eq!(ui.backend.messages.len(), 1);
    assert!(matches!(
        ui.backend.messages[0].buttons,
        MessageButtons::OkCancel
    ));
    // It has not: the storage question comes back, so another disk can be chosen.
    let huge = u64::MAX / 4;
    assert_eq!(
        ui.copy_place(&scene.scratch.0.join("default"), huge, &copy)
            .unwrap(),
        None
    );
    assert_eq!(ui.backend.messages[1].title, "OpenMT2001 game storage");
    assert!(
        ui.backend.messages[1]
            .description
            .contains("cannot be used")
    );
}

#[test]
fn a_copy_that_is_already_version_1_4_is_not_offered_a_patch() {
    let scene = Scene::new("SETUP_SEQUENCE_ALREADY_14");
    let paths = super::super::discovery::tests::tree(&scene.scratch.0.join("installed"));
    let source = |version: &str| SourceSpec {
        path: paths.assets.clone(),
        kind: "Installed folder".into(),
        version: version.into(),
        executable_sha256: String::new(),
        locale: "usa".into(),
    };
    for (version, patch_dialogs) in [("1.4", 0), ("1.3", 1), ("unrecognized", 1)] {
        let mut launch = Launch::new(
            false,
            false,
            Console::Other {
                stderr_is_terminal: false,
            },
        );
        let mut flow = Flow(NativeDialogs {
            launch: &mut launch,
            selected_data: None,
            storage: None,
            backend: FakeBackend {
                // Skip patch when it is offered, then Cancel setup at the report.
                replies: if patch_dialogs == 0 {
                    vec![Reply::Cancel]
                } else {
                    vec![SECOND, Reply::Cancel]
                }
                .into(),
                ..Default::default()
            },
        });
        let mut config = Config::default();
        let result = optional_patch(
            paths.clone(),
            &mut config,
            &scene.config(),
            &mut flow,
            &|| Ok(scene.data()),
            source(version),
            &[],
        );
        assert!(result.unwrap().is_none());
        let titles: Vec<_> = flow
            .0
            .backend
            .messages
            .iter()
            .map(|m| m.title.as_str())
            .collect();
        let offers = titles
            .iter()
            .filter(|t| t.contains("optional patch"))
            .count();
        assert_eq!(offers, patch_dialogs, "{version}: {titles:?}");
    }
}

/// Every answer that means "no" or "close": what the Linux helpers, rfd on
/// macOS and rfd on Windows give for Cancel, the title-bar close and Escape.
fn cancel_answers() -> Vec<Reply> {
    vec![Reply::Cancel, Reply::Custom("Cancel setup".into())]
}

#[test]
fn cancel_at_every_question_stops_setup_and_leaves_nothing_behind() {
    let scene = Scene::new("SETUP_SEQUENCE_CANCEL_EACH");
    let (answers, picks) = iso_with_patch(&scene);
    let questions = answers.len();
    for cancel in cancel_answers() {
        for at in 0..questions {
            let mut replies = answers[..at].to_vec();
            replies.push(cancel.clone());
            let (titles, result, backend) = scene.run(replies, picks.clone());
            assert!(
                result.as_ref().is_ok_and(Option::is_none),
                "question {at} ({cancel:?}): {result:?}"
            );
            assert_eq!(
                titles.len(),
                at + 1,
                "nothing is asked after a Cancel: {titles:?}"
            );
            assert!(!scene.residue().0, "no settings after question {at}");
            let (_, files) = scene.residue();
            assert_eq!(files, 0, "no copy left after question {at} ({cancel:?})");
            assert!(backend.replies.is_empty());
        }
    }
}

#[test]
fn cancel_keeps_the_previous_setup_byte_for_byte() {
    let scene = Scene::new("SETUP_SEQUENCE_KEEP_PREVIOUS");
    // A finished setup first.
    let (replies, picks) = iso_with_patch(&scene);
    let (_, first, _) = scene.run(replies, picks.clone());
    let first = first.unwrap().unwrap();
    let before = std::fs::read(scene.config()).unwrap();
    let copies = || {
        std::fs::read_dir(scene.data())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<std::collections::BTreeSet<_>>()
    };
    let kept = copies();
    let (answers, _) = iso_with_patch(&scene);
    for at in 0..answers.len() {
        let mut replies = answers[..at].to_vec();
        replies.push(Reply::Cancel);
        let (_, result, _) = scene.run(replies, picks.clone());
        assert!(result.unwrap().is_none());
        assert_eq!(
            std::fs::read(scene.config()).unwrap(),
            before,
            "question {at}"
        );
        assert_eq!(copies(), kept, "question {at} left a copy behind");
        assert!(first.assets.is_dir());
        first.validate().unwrap();
    }
}

#[test]
fn a_cancelled_file_chooser_goes_back_one_question_and_never_saves() {
    let scene = Scene::new("SETUP_SEQUENCE_CHOOSER_CANCEL");
    // ISO chooser cancelled: the source question comes back, then Cancel.
    let (titles, result, _) = scene.run(vec![SECOND, Reply::Cancel], vec![None]);
    assert!(result.unwrap().is_none());
    assert_eq!(titles, ["OpenMT2001 setup", "OpenMT2001 setup"]);
    // Patch chooser cancelled: the patch offer comes back, and Skip patch
    // still finishes with the disc as it is.
    let (titles, result, _) = scene.run(
        vec![SECOND, FIRST, FIRST, SECOND, FIRST],
        vec![Some(scene.iso.clone()), None],
    );
    assert!(result.unwrap().is_some());
    assert_eq!(
        titles
            .iter()
            .filter(|t| t.contains("optional patch"))
            .count(),
        2
    );
}

#[test]
fn the_folder_buttons_close_and_standard_answers_mean_the_same_on_every_system() {
    // rfd on Windows without the new common controls answers Yes / No /
    // Cancel for custom buttons; with them it answers Custom(label). Both reach
    // the same choice, and an unknown answer is a cancel, never a "Start game".
    let scene = Scene::new("SETUP_SEQUENCE_WINDOWS_ANSWERS");
    let (titles, result, _) = scene.run(
        vec![
            Reply::Custom("ISO file".into()),
            Reply::Custom("Copy game files".into()),
            Reply::Custom("Skip patch".into()),
            Reply::Custom("Start game".into()),
        ],
        vec![Some(scene.iso.clone())],
    );
    assert!(result.unwrap().is_some());
    assert_eq!(titles.len(), 4);
    let scene = Scene::new("SETUP_SEQUENCE_WINDOWS_UNKNOWN");
    for odd in [Reply::Ok, Reply::Custom("Something else".into())] {
        let (_, result, _) = scene.run(
            vec![SECOND, FIRST, FIRST, Reply::Ok, odd.clone()],
            vec![Some(scene.iso.clone()), Some(scene.patch.clone())],
        );
        assert!(result.unwrap().is_none(), "{odd:?} must not start the game");
    }
}

#[test]
fn every_way_to_say_no_at_the_error_questions_ends_setup_without_saving() {
    let scene = Scene::new("SETUP_SEQUENCE_ERROR_QUESTIONS");
    let empty = scene.scratch.0.join("empty folder");
    std::fs::create_dir_all(&empty).unwrap();
    // A folder that is not a game: the error question offers OK and Cancel.
    // Windows can also hand back No for a closed box; none of these is OK.
    for no in [Reply::Cancel, Reply::No, Reply::Custom("Cancel".into())] {
        let (titles, result, backend) =
            scene.run(vec![FIRST, no.clone()], vec![Some(empty.clone())]);
        assert!(result.unwrap().is_none(), "{no:?}");
        assert_eq!(titles, ["OpenMT2001 setup", "OpenMT2001 setup"], "{no:?}");
        assert!(matches!(
            backend.messages[1].buttons,
            MessageButtons::OkCancel
        ));
        assert!(!scene.residue().0);
    }
    // The same box answered OK asks for the game files again.
    let (titles, result, _) = scene.run(
        vec![FIRST, Reply::Ok, Reply::Cancel],
        vec![Some(empty.clone()), None],
    );
    assert!(result.unwrap().is_none());
    assert_eq!(titles.len(), 3);
    // A file that is not a patch: the patch error question stays on the patch
    // step with "Choose another file / Skip patch / Cancel setup"; only Cancel
    // ends setup (Windows' No is the second button, "Skip patch").
    let not_a_patch = scene.scratch.0.join("not-a-patch.exe");
    std::fs::write(&not_a_patch, b"invented bytes").unwrap();
    for no in [Reply::Cancel, Reply::Custom("Cancel setup".into())] {
        let (titles, result, backend) = scene.run(
            vec![SECOND, FIRST, FIRST, no.clone()],
            vec![Some(scene.iso.clone()), Some(not_a_patch.clone())],
        );
        assert!(result.unwrap().is_none(), "{no:?}");
        assert_eq!(titles[3], "OpenMT2001 patch", "{titles:?} {no:?}");
        assert!(matches!(
            backend.messages[3].buttons,
            MessageButtons::YesNoCancelCustom(..)
        ));
        assert!(!scene.residue().0);
        assert_eq!(scene.residue().1, 0, "the disc copy is removed again");
    }
}

#[test]
fn closing_storage_details_returns_to_the_report_and_cancel_there_saves_nothing() {
    let scene = Scene::new("SETUP_SEQUENCE_DETAILS");
    for close in [Reply::Cancel, Reply::Custom("Back".into()), Reply::Ok] {
        let (titles, result, _) = scene.run(
            vec![SECOND, FIRST, SECOND, SECOND, close.clone(), Reply::Cancel],
            vec![Some(scene.iso.clone())],
        );
        assert!(result.unwrap().is_none(), "{close:?}");
        assert_eq!(
            titles.last().unwrap(),
            "OpenMT2001 setup report",
            "{close:?}"
        );
        assert_eq!(
            titles
                .iter()
                .filter(|t| *t == "OpenMT2001 setup report")
                .count(),
            2
        );
        assert_eq!(scene.residue(), (false, 0), "{close:?}");
        // Looking at the details writes only the details file, next to the
        // settings, never the settings themselves.
        let settings = scene.config().parent().unwrap().to_path_buf();
        let names: Vec<_> = std::fs::read_dir(&settings)
            .map(|entries| entries.map(|e| e.unwrap().file_name()).collect())
            .unwrap_or_default();
        assert!(names.iter().all(|n| n != "config.json"), "{names:?}");
    }
}

#[test]
fn a_near_miss_is_offered_after_the_chooser_and_taking_it_continues_the_same_sequence() {
    let scene = Scene::new("SETUP_SEQUENCE_NEAR_MISS");
    let downloads = scene.scratch.0.join("Downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    std::fs::copy(&scene.iso, downloads.join("game.iso")).unwrap();
    // "Folder or disc" -> the folder holds only the disc image -> the offer ->
    // "Use this one" -> copy -> skip the patch -> report -> start.
    let (titles, result, backend) = scene.run(
        vec![FIRST, FIRST, FIRST, SECOND, FIRST],
        vec![Some(downloads.clone())],
    );
    result.unwrap().expect("setup finished");
    assert_eq!(
        titles,
        [
            "OpenMT2001 setup",
            "OpenMT2001 setup",
            "OpenMT2001 game storage",
            "OpenMT2001 optional patch",
            "OpenMT2001 setup report",
        ]
    );
    assert!(
        backend.messages[1]
            .description
            .contains("holds a game disc image")
    );
    assert!(matches!(
        backend.messages[1].buttons,
        MessageButtons::YesNoCancelCustom(..)
    ));
    assert_eq!(backend.pickers.len(), 1, "the chooser opened once");
    // "Choose another" goes back to the first question; Cancel ends setup.
    for (answer, again) in [(SECOND, 3), (Reply::Cancel, 2)] {
        let scene = Scene::new("SETUP_SEQUENCE_NEAR_MISS_NO");
        let downloads = scene.scratch.0.join("Downloads");
        std::fs::create_dir_all(&downloads).unwrap();
        std::fs::copy(&scene.iso, downloads.join("game.iso")).unwrap();
        let (titles, result, _) = scene.run(
            vec![FIRST, answer.clone(), Reply::Cancel],
            vec![Some(downloads), None],
        );
        assert!(result.unwrap().is_none(), "{answer:?}");
        assert_eq!(titles.len(), again.min(3), "{answer:?} {titles:?}");
        assert!(!scene.residue().0);
    }
}
