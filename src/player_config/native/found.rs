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

/// Kept short: a Linux message dialog does not scroll.
pub(super) fn description(found: &[Candidate]) -> String {
    let Some(best) = found.first() else {
        return String::new();
    };
    let kind = match (best.source, best.version) {
        (Source::Installed, Some(version)) if version != "unrecognized" => {
            format!("Installed game, version {version}.")
        }
        (Source::Installed, _) => "Installed game.".into(),
        (Source::DiscFolder, _) => "Game disc (folder).".into(),
        (Source::DiscImage, _) => "Game disc image.".into(),
    };
    let more = match found.len() - 1 {
        0 => String::new(),
        1 => "\n1 more was found.".into(),
        n => format!("\n{n} more were found."),
    };
    format!(
        "Found your game:\n{}\n{kind}{more}\n\nYour files stay unchanged and no installer will run.",
        shown(&best.path)
    )
}

pub(super) fn offer(backend: &mut impl Backend, found: &[Candidate]) -> FoundSource {
    let Some(best) = found.first() else {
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
