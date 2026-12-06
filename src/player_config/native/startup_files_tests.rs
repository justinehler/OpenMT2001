//! A missing game file must never trap the player in a loop: whatever file is
//! gone, the next launch either starts the game or opens setup. When a launch
//! starts and the game then fails to load a file, the failed-launch marker
//! (`request_source_repair`) must send the launch after it into setup.
use super::*;
use crate::player_config::{content, discovery};

/// Counts what a launch does. Cancelling every question ends setup at once.
#[derive(Default)]
struct Probe {
    pickers: usize,
    failures: Vec<String>,
}
impl Dialogs for Probe {
    fn pick_folder(&mut self) -> Option<PathBuf> {
        self.pickers += 1;
        None
    }
    fn retry(&mut self, message: &str) -> bool {
        self.failures.push(message.into());
        false
    }
    fn continue_version(&mut self, _: &str) -> bool {
        true
    }
}

fn launch(file: &Path) -> (Option<GamePaths>, Probe) {
    let mut probe = Probe::default();
    let paths = resolve_setup_with_data(false, file, GamePaths::default(), &mut probe, || {
        panic!("no copy is made")
    })
    .unwrap();
    (paths, probe)
}

#[test]
fn removing_any_required_file_never_loops_the_next_launches() {
    let mut files: Vec<String> = content::engine_content()
        .into_iter()
        .map(|item| item.path)
        .collect();
    files.extend(["language/usa/tycoon.off", "language/usa/Warning.tga"].map(String::from));
    for relative in files {
        let temp = tempfile::tempdir().unwrap();
        let paths = discovery::tests::tree(&temp.path().join("game"));
        let file = temp.path().join("config/config.json");
        Config {
            game: Some(paths.clone()),
            ..Default::default()
        }
        .save(&file)
        .unwrap();
        let gone = temp
            .path()
            .join("game")
            .join(relative.replacen("Standard", "gamedata", 1));
        std::fs::remove_file(&gone).unwrap_or_else(|e| panic!("{relative}: {e}"));

        let (started, first) = launch(&file);
        if started.is_none() {
            // The startup check refused the copy: setup opened or said why.
            assert!(
                first.pickers + first.failures.len() > 0,
                "{relative}: a launch that does not start must open setup"
            );
            continue;
        }
        // The launch started, then the game could not load the missing file.
        // Its failure leaves the marker; the next launch must open setup.
        crate::player_config::request_source_repair(&file).unwrap();
        let (second, again) = launch(&file);
        assert!(
            second.is_none(),
            "{relative}: the next launch started again"
        );
        assert!(
            again.pickers > 0,
            "{relative}: the failed-launch marker was not honoured, so setup never opens"
        );
    }
}

#[test]
fn a_failed_load_promises_setup_only_when_the_next_launch_will_open_it() {
    // (arguments given, started from the desktop, automation)
    for (has_arguments, desktop, automation, dialog, promise) in [
        (false, true, false, true, true),
        // A shortcut with arguments: errors are shown, but the next launch
        // skips setup unless `--setup` is passed, so nothing may be promised.
        (true, true, false, true, false),
        (false, false, false, false, false),
        (true, false, false, false, false),
        (false, true, true, false, false),
    ] {
        let console = Console::Other {
            stderr_is_terminal: !desktop,
        };
        let launch = Launch::new(has_arguments, automation, console);
        assert_eq!(
            launch.show_fatal_dialog(),
            dialog,
            "{has_arguments} {desktop} {automation}"
        );
        assert_eq!(
            launch.show_fatal_dialog() && launch.next_launch_opens_setup(),
            promise,
            "{has_arguments} {desktop} {automation}"
        );
        // The promise is only kept if the launch really opens setup.
        if promise {
            assert!(launch.use_setup(false, false));
        }
    }
}
