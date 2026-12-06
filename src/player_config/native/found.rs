//! The one question asked before the file chooser, when the search found a
//! copy of the game: use it, or go on to the chooser.
use super::{
    MessageButtons, MessageDialogResult, MessageLevel,
    backend::{Backend, MessageDialog},
};
use crate::player_config::{
    locate::{Candidate, Source},
    setup_report::compact_path,
};
use std::path::PathBuf;

pub(super) enum FoundSource {
    /// Nothing was found, or the player wants to choose themselves.
    Chooser,
    Use(PathBuf),
    /// Cancel closes setup, as in every other setup question.
    Cancel,
}

/// Windows resolves folders to `\\?\C:\...`; people know `C:\...`.
fn shown(path: &std::path::Path) -> String {
    let text = path.to_string_lossy();
    let plain = text.strip_prefix(r"\\?\").unwrap_or(&text);
    compact_path(std::path::Path::new(plain))
}

const USE: &str = "Use this one";
const CHOOSE: &str = "Choose another";

/// The copies setup can use; a Minimum install is not one of them.
fn usable(found: &[Candidate]) -> impl Iterator<Item = &Candidate> {
    found
        .iter()
        .filter(|candidate| candidate.source != Source::MinimumInstall)
}
pub(super) fn has_usable(found: &[Candidate]) -> bool {
    usable(found).next().is_some()
}
/// The Minimum install the search found, if any (#1527).
pub(super) fn minimum_install(found: &[Candidate]) -> Option<PathBuf> {
    found
        .iter()
        .find(|candidate| candidate.source == Source::MinimumInstall)
        .map(|candidate| candidate.path.clone())
}

/// A place for a few lines of a narrow dialog: both ends are kept.
fn briefly(path: &std::path::Path) -> String {
    let text = shown(path);
    let length = text.chars().count();
    if length <= 50 {
        return text;
    }
    let head: String = text.chars().take(14).collect();
    let tail: String = text.chars().skip(length - 35).collect();
    format!("{head}…{tail}")
}

/// The sentence that says why a Minimum install is not offered itself.
fn minimum_note(path: &std::path::Path) -> String {
    format!(
        "Found a Minimum install of the game at {}; it needs your disc or ISO too.",
        briefly(path)
    )
}

const FIRST_QUESTION: &str = "OpenMT2001 needs your own full copy of Monopoly Tycoon. Choose its installed folder, the folder of the game disc, or an ISO file of the disc. A 1.4 patch alone is not a full game; you can add it after choosing the full copy. If you have no copy yet, close setup and find your own first. Your files stay unchanged and no installer will run.";

/// The question before the chooser. When the search found a Minimum install
/// it says that is the reason for asking, instead of the general text.
pub(super) fn first_question(minimum: Option<&std::path::Path>) -> String {
    match minimum {
        None => FIRST_QUESTION.into(),
        Some(path) => format!(
            "{}\n\nChoose your game disc, or an ISO file of it.\n\nYour files stay unchanged and no installer will run.",
            minimum_note(path)
        ),
    }
}

/// Kept short: a Linux message dialog does not scroll.
pub(super) fn description(found: &[Candidate]) -> String {
    let Some(best) = usable(found).next() else {
        return String::new();
    };
    let kind = match (best.source, best.version) {
        (Source::Installed, Some(version)) if version != "unrecognized" => {
            format!("Installed game, version {version}.")
        }
        (Source::Installed, _) => "Installed game.".into(),
        (Source::DiscFolder, _) => "Game disc (folder).".into(),
        (Source::DiscImage, _) => "Game disc image.".into(),
        (Source::MinimumInstall, _) => "Minimum install.".into(),
    };
    let more = match usable(found).count() - 1 {
        0 => String::new(),
        1 => "\n1 more was found.".into(),
        n => format!("\n{n} more were found."),
    };
    // A disc is what a Minimum install is missing: say so beside the offer.
    let minimum = match (best.source, minimum_install(found)) {
        (Source::DiscFolder | Source::DiscImage, Some(path)) => {
            format!("\n\n{}", minimum_note(&path))
        }
        _ => String::new(),
    };
    format!(
        "Found your game:\n{}\n{kind}{more}{minimum}\n\nYour files stay unchanged and no installer will run.",
        shown(&best.path)
    )
}

pub(super) fn offer(backend: &mut impl Backend, found: &[Candidate]) -> FoundSource {
    let Some(best) = usable(found).next() else {
        return FoundSource::Chooser;
    };
    match MessageDialog::new()
        .set_title("OpenMT2001 setup")
        .set_level(MessageLevel::Info)
        .set_description(description(found))
        .set_buttons(MessageButtons::YesNoCancelCustom(
            USE.into(),
            CHOOSE.into(),
            "Cancel setup".into(),
        ))
        .show(backend)
    {
        MessageDialogResult::Custom(choice) if choice == USE => FoundSource::Use(best.path.clone()),
        MessageDialogResult::Custom(choice) if choice == CHOOSE => FoundSource::Chooser,
        _ => FoundSource::Cancel,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Dialogs, resolve_setup_with_data};
    use super::*;
    use crate::player_config::{
        Config, GamePaths, discovery::tests::tree, locate::Source,
        native::backend::tests::FakeBackend,
    };
    use std::{collections::VecDeque, path::Path};

    fn candidate(path: &str, source: Source, version: Option<&'static str>) -> Candidate {
        Candidate::for_tests(path.into(), source, version)
    }
    fn lines(text: &str) -> usize {
        text.lines()
            .map(|line| line.chars().count().div_ceil(40).max(1))
            .sum()
    }

    #[test]
    fn the_dialog_stays_short_enough_for_a_dialog_that_does_not_scroll() {
        let long = format!(
            "/home/someone-with-a-long-name/{}/Monopoly Tycoon",
            "folder-".repeat(20)
        );
        for found in [
            vec![candidate(&long, Source::Installed, Some("1.4"))],
            vec![
                candidate(&long, Source::DiscImage, None),
                candidate("/invented/disc-a", Source::DiscFolder, None),
                candidate("/invented/disc-b", Source::DiscFolder, None),
            ],
        ] {
            let text = description(&found);
            assert!(lines(&text) <= 12, "{} lines:\n{text}", lines(&text));
        }
        let text = description(&[
            candidate("/a", Source::Installed, Some("1.4")),
            candidate("/invented/disc-a", Source::DiscFolder, None),
        ]);
        assert!(text.contains("Installed game, version 1.4."));
        assert!(text.contains("1 more was found."));
        assert!(text.contains("no installer will run"));
    }

    #[test]
    fn each_button_means_what_it_says() {
        let found = [candidate("/invented/game", Source::Installed, Some("1.4"))];
        for (reply, expected) in [
            (MessageDialogResult::Yes, "use"),
            (MessageDialogResult::No, "chooser"),
            (MessageDialogResult::Cancel, "cancel"),
        ] {
            let mut backend = FakeBackend {
                replies: [reply].into(),
                ..Default::default()
            };
            let got = match offer(&mut backend, &found) {
                FoundSource::Use(path) => {
                    assert_eq!(path, PathBuf::from("/invented/game"));
                    "use"
                }
                FoundSource::Chooser => "chooser",
                FoundSource::Cancel => "cancel",
            };
            assert_eq!(got, expected);
            assert_eq!(backend.messages.len(), 1);
            assert!(backend.pickers.is_empty());
        }
        let mut backend = FakeBackend::default();
        assert!(matches!(offer(&mut backend, &[]), FoundSource::Chooser));
        assert!(backend.messages.is_empty());
    }

    const WINE_INSTALL: &str =
        "/home/someone/.wine/drive_c/Program Files (x86)/Infogrames Interactive/Monopoly Tycoon";

    #[test]
    fn a_minimum_install_is_the_reason_given_beside_the_disc_that_is_offered() {
        let found = [
            candidate("/home/someone/Downloads/disc.iso", Source::DiscImage, None),
            candidate(WINE_INSTALL, Source::MinimumInstall, Some("1.0")),
        ];
        let text = description(&found);
        // Paths are shown the way the system spells them.
        let disc = shown(Path::new("/home/someone/Downloads/disc.iso"));
        assert!(
            text.starts_with(&format!("Found your game:\n{disc}\nGame disc image.")),
            "{text}"
        );
        assert!(
            text.contains("Found a Minimum install of the game at "),
            "{text}"
        );
        assert!(text.contains("it needs your disc or ISO too."), "{text}");
        assert!(text.contains("no installer will run"), "{text}");
        // The install is not counted among the copies that could be used.
        assert!(!text.contains("more"), "{text}");
        assert!(lines(&text) <= 12, "{} lines:\n{text}", lines(&text));
        assert!(
            crate::player_config::problem::tests_support::lines(&text, 28) <= 14,
            "{text}"
        );
        // A usable installed copy ranks first and needs no such sentence.
        let text = description(&[
            candidate("/invented/game", Source::Installed, Some("1.4")),
            candidate(WINE_INSTALL, Source::MinimumInstall, None),
        ]);
        assert!(!text.contains("Minimum"), "{text}");
        // The answer is the disc.
        let mut backend = FakeBackend {
            replies: [MessageDialogResult::Yes].into(),
            ..Default::default()
        };
        assert!(matches!(
            offer(&mut backend, &found),
            FoundSource::Use(path) if path == Path::new("/home/someone/Downloads/disc.iso")
        ));
        assert!(backend.messages[0].description.contains("Minimum install"));
    }

    #[test]
    fn a_minimum_install_alone_changes_the_first_question_and_is_never_offered() {
        let found = [candidate(WINE_INSTALL, Source::MinimumInstall, Some("1.0"))];
        let mut backend = FakeBackend::default();
        assert!(!has_usable(&found));
        assert!(matches!(offer(&mut backend, &found), FoundSource::Chooser));
        assert!(backend.messages.is_empty());
        assert_eq!(minimum_install(&found), Some(PathBuf::from(WINE_INSTALL)));
        assert_eq!(minimum_install(&[]), None);

        let text = first_question(Some(Path::new(WINE_INSTALL)));
        assert!(
            text.starts_with("Found a Minimum install of the game at "),
            "{text}"
        );
        assert!(text.contains("it needs your disc or ISO too."), "{text}");
        assert!(
            text.contains("Choose your game disc, or an ISO file of it."),
            "{text}"
        );
        assert!(text.contains("no installer will run"), "{text}");
        assert!(
            crate::player_config::problem::tests_support::lines(&text, 28) <= 14,
            "{text}"
        );
        // Without one it is the ordinary question.
        assert!(first_question(None).starts_with("OpenMT2001 needs your own full copy"));
    }

    #[test]
    fn the_search_result_reaches_the_questions_the_player_sees() {
        use crate::player_config::native::{Console, Launch, NativeDialogs};
        let launch = || {
            Launch::new(
                false,
                false,
                Console::Other {
                    stderr_is_terminal: false,
                },
            )
        };
        let questions = |launch: &mut Launch, found: &[Candidate], replies| {
            let mut ui = NativeDialogs {
                launch,
                selected_data: None,
                storage: None,
                backend: FakeBackend {
                    replies,
                    ..Default::default()
                },
            };
            let first = ui.offer_found(found);
            let asked = ui.backend.messages.len();
            let picked = ui.pick_folder();
            let messages: Vec<_> = ui
                .backend
                .messages
                .iter()
                .map(|message| message.description.clone())
                .collect();
            (first, asked, picked, messages)
        };
        // Only a Minimum install: no offer; the one question names it, with
        // the same three buttons as the ordinary question.
        let mut one = launch();
        let (first, asked, _, messages) = questions(
            &mut one,
            &[candidate(WINE_INSTALL, Source::MinimumInstall, None)],
            [MessageDialogResult::Cancel].into(),
        );
        assert!(matches!(first, FoundSource::Chooser));
        assert_eq!((asked, messages.len()), (0, 1));
        assert!(
            messages[0].starts_with("Found a Minimum install"),
            "{}",
            messages[0]
        );
        // Nothing found: the ordinary question, unchanged.
        let mut none = launch();
        let (_, _, _, messages) = questions(&mut none, &[], [MessageDialogResult::Cancel].into());
        assert!(messages[0].starts_with("OpenMT2001 needs your own full copy"));
        // A disc beside it: the offer carries the sentence; "Choose another"
        // reaches the question that names the install.
        let mut both = launch();
        let (first, asked, _, messages) = questions(
            &mut both,
            &[
                candidate("/invented/disc.iso", Source::DiscImage, None),
                candidate(WINE_INSTALL, Source::MinimumInstall, None),
            ],
            [
                MessageDialogResult::Custom(CHOOSE.into()),
                MessageDialogResult::Cancel,
            ]
            .into(),
        );
        assert!(matches!(first, FoundSource::Chooser));
        assert_eq!((asked, messages.len()), (1, 2));
        assert!(messages[0].contains("Minimum install"), "{}", messages[0]);
        assert!(messages[1].starts_with("Found a Minimum install"));
    }

    struct Scripted {
        found: VecDeque<FoundSource>,
        found_calls: usize,
        folders: VecDeque<PathBuf>,
        picks: usize,
        errors: Vec<String>,
    }
    impl Scripted {
        fn new(found: Vec<FoundSource>, folders: Vec<PathBuf>) -> Self {
            Self {
                found: found.into(),
                found_calls: 0,
                folders: folders.into(),
                picks: 0,
                errors: Vec::new(),
            }
        }
    }
    impl Dialogs for Scripted {
        fn found_source(&mut self) -> FoundSource {
            self.found_calls += 1;
            self.found.pop_front().unwrap_or(FoundSource::Chooser)
        }
        fn pick_folder(&mut self) -> Option<PathBuf> {
            self.picks += 1;
            self.folders.pop_front()
        }
        fn retry(&mut self, message: &str) -> bool {
            self.errors.push(message.into());
            true
        }
        fn continue_version(&mut self, _: &str) -> bool {
            true
        }
    }
    fn setup(dialogs: &mut Scripted, config: &Path) -> Result<Option<GamePaths>, String> {
        let data = config.parent().unwrap().join("data");
        resolve_setup_with_data(true, config, GamePaths::default(), dialogs, move || {
            Ok(data.clone())
        })
    }

    #[test]
    fn use_this_one_goes_straight_to_the_report_without_the_chooser() {
        let temp = tempfile::tempdir().unwrap();
        let game = temp.path().join("game");
        std::fs::create_dir_all(&game).unwrap();
        let expected = tree(&game);
        let mut ui = Scripted::new(vec![FoundSource::Use(game)], vec![]);
        let paths = setup(&mut ui, &temp.path().join("config/config.json"))
            .unwrap()
            .unwrap();
        // Setup links the assets into its own view; the game files are the found ones.
        assert_eq!(paths.executable, expected.executable);
        paths.validate().unwrap();
        assert_eq!((ui.found_calls, ui.picks), (1, 0));
        let saved = Config::load(&temp.path().join("config/config.json")).unwrap();
        assert_eq!(saved.game, Some(paths));
    }

    #[test]
    fn choose_another_opens_the_chooser_and_cancel_closes_setup() {
        let temp = tempfile::tempdir().unwrap();
        let game = temp.path().join("game");
        std::fs::create_dir_all(&game).unwrap();
        tree(&game);
        let mut ui = Scripted::new(vec![FoundSource::Chooser], vec![game]);
        assert!(
            setup(&mut ui, &temp.path().join("a/config.json"))
                .unwrap()
                .is_some()
        );
        assert_eq!((ui.found_calls, ui.picks), (1, 1));
        let mut ui = Scripted::new(vec![FoundSource::Cancel], vec![temp.path().join("never")]);
        assert!(
            setup(&mut ui, &temp.path().join("b/config.json"))
                .unwrap()
                .is_none()
        );
        assert_eq!((ui.found_calls, ui.picks), (1, 0));
    }

    #[test]
    fn a_found_source_that_fails_falls_back_to_the_chooser_and_is_not_offered_again() {
        let temp = tempfile::tempdir().unwrap();
        let game = temp.path().join("game");
        std::fs::create_dir_all(&game).unwrap();
        tree(&game);
        let empty = temp.path().join("moved-away");
        std::fs::create_dir_all(&empty).unwrap();
        let mut ui = Scripted::new(vec![FoundSource::Use(empty)], vec![game]);
        assert!(
            setup(&mut ui, &temp.path().join("config/config.json"))
                .unwrap()
                .is_some()
        );
        assert_eq!(ui.errors.len(), 1);
        assert_eq!((ui.found_calls, ui.picks), (1, 1));
    }

    #[test]
    fn dialogs_that_do_not_search_go_straight_to_the_chooser() {
        struct Plain;
        impl Dialogs for Plain {
            fn pick_folder(&mut self) -> Option<PathBuf> {
                None
            }
            fn retry(&mut self, _: &str) -> bool {
                false
            }
            fn continue_version(&mut self, _: &str) -> bool {
                false
            }
        }
        assert!(matches!(Plain.found_source(), FoundSource::Chooser));
    }
}
