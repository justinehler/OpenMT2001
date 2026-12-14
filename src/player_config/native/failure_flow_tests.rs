//! The setup flow when the person picks the wrong thing: every rejection is in
//! plain words, near misses are explained or offered, the failure comes before
//! any question about a patch, and a second setup tidies the first one's copy.
use super::*;
use crate::player_config::{
    disc::tests::{synthetic, synthetic_iso},
    discovery,
};
use std::{collections::VecDeque, fs};

#[derive(Default)]
struct Flow {
    folders: VecDeque<PathBuf>,
    picks: usize,
    retries: Vec<String>,
    offers: Vec<(String, PathBuf)>,
    answer: Option<Offer>,
    technical: Vec<String>,
    patches: VecDeque<PatchChoice>,
    patch_picks: usize,
    patch_problems: Vec<String>,
    reports: Vec<String>,
}
impl Flow {
    fn picking(folders: &[&Path]) -> Self {
        Self {
            folders: folders.iter().map(|p| p.to_path_buf()).collect(),
            ..Default::default()
        }
    }
}
impl Dialogs for Flow {
    fn pick_folder(&mut self) -> Option<PathBuf> {
        self.picks += 1;
        self.folders.pop_front()
    }
    fn retry(&mut self, message: &str) -> bool {
        self.retries.push(message.into());
        !self.folders.is_empty()
    }
    fn technical(&mut self, detail: &str) {
        self.technical.push(detail.into());
    }
    fn offer(&mut self, message: &str, alternative: &Path) -> Offer {
        self.offers.push((message.into(), alternative.into()));
        self.answer.unwrap_or(Offer::Cancel)
    }
    fn pick_patch(&mut self, _: &str) -> PatchChoice {
        self.patch_picks += 1;
        self.patches.pop_front().unwrap_or(PatchChoice::Skip)
    }
    fn patch_problem(&mut self, message: &str, _: &str) -> PatchChoice {
        self.patch_problems.push(message.into());
        self.patches.pop_front().unwrap_or(PatchChoice::Skip)
    }
    fn final_report(&mut self, message: &str, _: bool) -> bool {
        self.reports.push(message.into());
        true
    }
    fn continue_version(&mut self, _: &str) -> bool {
        true
    }
}

fn run(flow: &mut Flow, root: &Path) -> Option<GamePaths> {
    let data = root.join("data");
    resolve_setup_with_data(
        true,
        &root.join("config/config.json"),
        GamePaths::default(),
        flow,
        || Ok(data.clone()),
    )
    .unwrap()
}
/// Whether `path` is inside `root`, however each is spelled (Windows adds a
/// `\\?\` prefix to the canonical form of the copy's folder).
fn inside(path: &Path, root: &Path) -> bool {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    real(path).starts_with(real(root))
}
fn lines(text: &str) -> usize {
    crate::player_config::problem::tests_support::lines(text, 28)
}

#[test]
fn an_incomplete_folder_is_refused_before_any_patch_question() {
    let temp = tempfile::tempdir().unwrap();
    let broken = discovery::tests::tree(&temp.path().join("broken"));
    fs::remove_dir_all(broken.assets.join("scripts")).unwrap();
    let good = discovery::tests::tree(&temp.path().join("good"));
    let mut flow = Flow::picking(&[&broken.assets, &good.assets]);
    assert!(run(&mut flow, temp.path()).is_some());
    assert_eq!(flow.retries.len(), 1);
    let text = &flow.retries[0];
    assert!(
        text.contains("is missing") && text.contains("the scripts folder"),
        "{text}"
    );
    for developer in [
        "Found:",
        "unrecognized",
        "Recognized original versions",
        "Rules target",
    ] {
        assert!(!text.contains(developer), "{text}");
    }
    assert!(
        !text.contains(temp.path().to_str().unwrap()),
        "no full path: {text}"
    );
    assert_eq!(
        flow.patch_picks, 1,
        "the patch question came only for the good folder"
    );
    assert_eq!(flow.reports.len(), 1);
    assert!(
        flow.technical[0].contains("scripts"),
        "{:?}",
        flow.technical
    );
}

#[test]
fn a_folder_with_files_deleted_is_refused_with_a_count_and_names() {
    let temp = tempfile::tempdir().unwrap();
    let broken = discovery::tests::tree(&temp.path().join("broken"));
    let removed = [
        "gamedata/route_smalltable.bin",
        "gamedata/SUNCOLS.tga",
        "gamedata/roadtextures/road_1940_A.tga",
        "scripts/DEFAULT/ai.lua",
        "language/usa/loading.tga",
    ];
    for name in removed {
        fs::remove_file(broken.assets.join(name)).unwrap();
    }
    let mut flow = Flow::picking(&[&broken.assets]);
    assert!(run(&mut flow, temp.path()).is_none());
    let text = &flow.retries[0];
    assert!(text.contains("missing 5 game files"), "{text}");
    assert!(text.contains("such as route_smalltable.bin"), "{text}");
    assert!(
        !text.contains("SUNCOLS"),
        "only a few names are shown: {text}"
    );
    // The log keeps every name.
    for name in ["SUNCOLS.tga", "road_1940_a.tga", "ai.lua", "loading.tga"] {
        assert!(
            flow.technical[0]
                .to_lowercase()
                .contains(&name.to_lowercase()),
            "{name}"
        );
    }
    assert_eq!(flow.patch_picks, 0);
}

#[test]
fn a_missing_publisher_movie_is_reported_but_the_game_may_start() {
    let temp = tempfile::tempdir().unwrap();
    let game = discovery::tests::tree(&temp.path().join("game"));
    fs::remove_file(game.assets.join("gamedata/infogrames.mpg")).unwrap();
    let mut flow = Flow::picking(&[&game.assets]);
    assert!(run(&mut flow, temp.path()).is_some());
    assert!(flow.retries.is_empty());
    assert!(
        flow.reports[0].contains("publisher movie"),
        "{}",
        flow.reports[0]
    );
}

#[test]
fn a_patch_may_still_supply_a_missing_language_bank() {
    let temp = tempfile::tempdir().unwrap();
    let game = discovery::tests::tree(&temp.path().join("game"));
    fs::remove_file(game.language.join("tycoon.bin")).unwrap();
    // Without a patch the missing bank is reported after "Skip patch".
    let mut flow = Flow::picking(&[&game.assets]);
    assert!(run(&mut flow, temp.path()).is_none());
    assert_eq!(flow.patch_picks, 1, "a patch could still add it");
    assert!(
        flow.retries[0].contains("tycoon.bin") || flow.retries[0].contains("language"),
        "{:?}",
        flow.retries
    );
}

#[test]
fn a_folder_holding_only_a_disc_image_offers_it_and_the_offer_is_taken() {
    let temp = tempfile::tempdir().unwrap();
    let downloads = temp.path().join("Downloads");
    synthetic(&temp.path().join("work"));
    fs::create_dir_all(&downloads).unwrap();
    synthetic_iso(
        &temp.path().join("work"),
        &downloads.join("Monopoly Tycoon.iso"),
    );
    fs::write(downloads.join("holiday.txt"), b"invented").unwrap();
    let mut flow = Flow::picking(&[&downloads]);
    flow.answer = Some(Offer::Use);
    let paths = run(&mut flow, temp.path()).expect("the offered image is used");
    assert!(inside(&paths.assets, &temp.path().join("data")));
    assert_eq!(flow.picks, 1, "the chooser opened once");
    let (message, alternative) = &flow.offers[0];
    assert_eq!(alternative, &downloads.join("Monopoly Tycoon.iso"));
    assert!(
        message.contains("holds a game disc image: 'Monopoly Tycoon.iso'"),
        "{message}"
    );
    assert!(message.contains("Use that one?"), "{message}");
    assert!(flow.retries.is_empty());
}

#[test]
fn declining_the_offer_returns_to_the_chooser_and_cancel_closes_setup() {
    let temp = tempfile::tempdir().unwrap();
    // Further down than setup looks by itself (three folders below the chosen
    // one), so the folder is offered instead of used.
    let outer = temp.path().join("outer");
    synthetic(&outer.join("inner/second/third"));
    let elsewhere = discovery::tests::tree(&temp.path().join("elsewhere"));
    // Choose another: the person's second pick is used instead.
    let mut flow = Flow::picking(&[&outer, &elsewhere.assets]);
    flow.answer = Some(Offer::Choose);
    assert!(run(&mut flow, temp.path()).is_some());
    assert_eq!((flow.picks, flow.offers.len()), (2, 1));
    assert!(
        flow.offers[0]
            .0
            .contains("The game looks to be in the folder inside it: 'inner'"),
        "{}",
        flow.offers[0].0
    );
    // Cancel setup: nothing is chosen and nothing is saved.
    let mut flow = Flow::picking(&[&outer]);
    flow.answer = Some(Offer::Cancel);
    let temp_two = tempfile::tempdir().unwrap();
    assert!(run(&mut flow, temp_two.path()).is_none());
    assert!(!temp_two.path().join("config/config.json").exists());
}

#[test]
fn two_game_folders_inside_are_not_guessed_between() {
    let temp = tempfile::tempdir().unwrap();
    let outer = temp.path().join("outer");
    synthetic(&outer.join("first"));
    synthetic(&outer.join("second"));
    let mut flow = Flow::picking(&[&outer]);
    flow.answer = Some(Offer::Use);
    assert!(run(&mut flow, temp.path()).is_none());
    assert!(flow.offers.is_empty(), "no shortcut when two copies fit");
    assert!(
        flow.retries[0].contains("does not look like Monopoly Tycoon"),
        "{}",
        flow.retries[0]
    );
}

#[test]
fn a_folder_with_only_a_patch_and_a_patch_chosen_as_the_game_are_named_as_patches() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("Patches");
    fs::create_dir_all(&folder).unwrap();
    let patch = folder.join("MTPatch1_4.exe");
    fs::write(&patch, b"invented").unwrap();
    for picked in [&folder, &patch] {
        let mut flow = Flow::picking(&[picked]);
        assert!(run(&mut flow, temp.path()).is_none());
        let text = &flow.retries[0];
        assert!(
            text.contains("patch") && text.contains("not the full game"),
            "{text}"
        );
        assert!(text.contains("setup asks for the patch later"), "{text}");
        assert!(flow.offers.is_empty());
        for developer in ["volume descriptor", "data1", "buffer"] {
            assert!(!text.contains(developer), "{text}");
        }
    }
}

#[test]
fn each_wrong_pick_gets_plain_words_and_a_dialog_that_fits_a_short_screen() {
    let temp = tempfile::tempdir().unwrap();
    let empty = temp
        .path()
        .join("an empty folder with a rather long name indeed");
    fs::create_dir_all(&empty).unwrap();
    let text_file = temp.path().join("notes.txt");
    fs::write(&text_file, b"invented notes").unwrap();
    let empty_file = temp.path().join("empty.iso");
    fs::write(&empty_file, b"").unwrap();
    let cut = temp.path().join("cut.iso");
    synthetic(&temp.path().join("work"));
    synthetic_iso(&temp.path().join("work"), &cut);
    let length = fs::metadata(&cut).unwrap().len();
    fs::OpenOptions::new()
        .write(true)
        .open(&cut)
        .unwrap()
        .set_len(length / 3)
        .unwrap();
    let unfinished = temp.path().join("unfinished");
    synthetic(&unfinished);
    fs::remove_file(unfinished.join("monopoly tycoon/data1.cab")).unwrap();
    for (picked, expected) in [
        (&empty, "does not look like Monopoly Tycoon"),
        (&text_file, "not a game disc image"),
        (&empty_file, "not a game disc image"),
        (&cut, "cut short or damaged"),
        (&unfinished, "missing"),
    ] {
        let mut flow = Flow::picking(&[picked]);
        assert!(run(&mut flow, temp.path()).is_none());
        let text = &flow.retries[0];
        assert!(text.contains(expected), "{picked:?}: {text}");
        for developer in [
            "data1.hdr",
            "failed to fill",
            "ISO volume",
            "Folder check",
            "Disc/image",
            "os error",
            "symlink",
        ] {
            assert!(!text.contains(developer), "{picked:?}: {text}");
        }
        assert!(text.matches('\n').count() >= 2);
        // The retry dialog adds one blank line and a two-line footer.
        assert!(
            lines(text) + 3 <= 14,
            "{picked:?}: {} lines\n{text}",
            lines(text) + 3
        );
        assert!(!flow.technical.is_empty());
    }
}

#[cfg(unix)]
#[test]
fn a_shortcut_in_a_disc_folder_is_named() {
    let temp = tempfile::tempdir().unwrap();
    let disc = temp.path().join("disc");
    synthetic(&disc);
    // A shortcut nobody needs is left out of the reading, as a stray file is.
    std::os::unix::fs::symlink(temp.path(), disc.join("monopoly tycoon/max/my shortcut")).unwrap();
    // One in the place of a file the game needs is named.
    let needed = disc.join("monopoly tycoon/max/archive.bin");
    fs::remove_file(&needed).unwrap();
    std::os::unix::fs::symlink(temp.path(), &needed).unwrap();
    let mut flow = Flow::picking(&[&disc]);
    assert!(run(&mut flow, temp.path()).is_none());
    let text = &flow.retries[0];
    assert!(
        text.contains("shortcut (link) that setup cannot read"),
        "{text}"
    );
    assert!(text.contains("'archive.bin'"), "{text}");
    assert!(!text.contains("my shortcut"), "{text}");
    assert!(!text.contains("symlink"), "{text}");
}

#[test]
fn a_wrong_patch_stays_on_the_patch_step_and_can_be_skipped() {
    let temp = tempfile::tempdir().unwrap();
    let game = discovery::tests::tree(&temp.path().join("game"));
    let notes = temp.path().join("notes.txt");
    fs::write(&notes, b"invented notes").unwrap();
    let mut flow = Flow::picking(&[&game.assets]);
    flow.patches = [PatchChoice::File(notes), PatchChoice::Skip].into();
    assert!(run(&mut flow, temp.path()).is_some());
    assert_eq!(
        flow.patch_picks, 1,
        "the retry dialog handled the second answer"
    );
    let text = &flow.patch_problems[0];
    assert!(text.starts_with("You chose 'notes.txt'."), "{text}");
    assert!(text.contains("not a Monopoly Tycoon patch"), "{text}");
    for developer in ["overlay", "CAB", "regular file"] {
        assert!(!text.contains(developer), "{text}");
    }
    assert!(
        flow.technical
            .iter()
            .any(|t| t.contains("Cannot plan patch overlay"))
    );
    assert!(flow.retries.is_empty());
}

#[test]
fn a_second_full_setup_removes_the_first_copy_and_leaves_the_persons_files() {
    let temp = tempfile::tempdir().unwrap();
    let disc = temp.path().join("disc");
    synthetic(&disc);
    let installed = discovery::tests::tree(&temp.path().join("My Games/disc-mine"));
    let data = temp.path().join("data");
    let first = run(&mut Flow::picking(&[&disc]), temp.path()).unwrap();
    assert!(inside(&first.assets, &data));
    let copies = |data: &Path| -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(data)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    assert_eq!(copies(&data).len(), 1);
    // Second setup of another disc copy: the first copy goes, the new one stays.
    let second = run(&mut Flow::picking(&[&disc]), temp.path()).unwrap();
    let names = copies(&data);
    assert_eq!(names.len(), 1, "{names:?}");
    assert!(inside(&second.assets, &data.join(&names[0])));
    assert!(!first.assets.exists(), "the first copy was removed");
    assert!(
        disc.join("monopoly tycoon/data1.hdr").is_file(),
        "the disc is untouched"
    );
    // Setup of the person's own installed folder (named like a copy): the
    // engine copy goes, the person's folder never does.
    let third = run(&mut Flow::picking(&[&installed.assets]), temp.path()).unwrap();
    assert!(!inside(&third.assets, &data));
    assert!(copies(&data).is_empty(), "{:?}", copies(&data));
    assert!(installed.assets.join("mc.exe").is_file());
    // A cancelled setup removes nothing.
    let fourth = run(&mut Flow::picking(&[&disc]), temp.path()).unwrap();
    let kept = copies(&data);
    let mut cancelling = Flow::picking(&[&disc]);
    cancelling.patches = [PatchChoice::Cancel].into();
    assert!(run(&mut cancelling, temp.path()).is_none());
    assert_eq!(copies(&data), kept);
    assert!(fourth.assets.exists());
}

#[test]
fn a_failed_removal_does_not_fail_setup() {
    // The data folder holds a lookalike that cannot be listed as a copy; the
    // setup still succeeds and the folder stays.
    let temp = tempfile::tempdir().unwrap();
    let disc = temp.path().join("disc");
    synthetic(&disc);
    let data = temp.path().join("data");
    fs::create_dir_all(data.join("disc-hollow/notes")).unwrap();
    fs::write(data.join("disc-hollow/notes/mine.txt"), b"mine").unwrap();
    assert!(run(&mut Flow::picking(&[&disc]), temp.path()).is_some());
    assert!(data.join("disc-hollow/notes/mine.txt").is_file());
}

#[test]
fn choosers_open_beside_the_last_pick() {
    let temp = tempfile::tempdir().unwrap();
    let downloads = temp.path().join("Downloads");
    fs::create_dir_all(&downloads).unwrap();
    let mut launch = Launch::new(
        false,
        false,
        Console::Other {
            stderr_is_terminal: false,
        },
    );
    let mut ui = NativeDialogs {
        launch: &mut launch,
        selected_data: None,
        storage: None,
        backend: backend::tests::FakeBackend {
            replies: [
                MessageDialogResult::Yes,
                MessageDialogResult::Yes,
                MessageDialogResult::Yes,
            ]
            .into(),
            picks: [
                Some(downloads.join("game.iso")),
                Some(downloads.join("patch.exe")),
            ]
            .into(),
            ..Default::default()
        },
    };
    assert_eq!(ui.pick_folder(), Some(downloads.join("game.iso")));
    // The first chooser has a start folder (Downloads or home), never none
    // on a machine that has a home folder.
    if let Some(home) = std::env::var_os("HOME").filter(|home| Path::new(home).is_dir()) {
        let first = ui.backend.pickers[0]
            .0
            .directory
            .clone()
            .expect("a start folder");
        assert!(first.is_dir() && first.starts_with(home), "{first:?}");
    }
    let patch = ui.pick_patch("Invented installation");
    assert!(matches!(patch, PatchChoice::File(_)));
    assert_eq!(
        ui.backend.pickers[1].0.directory.as_deref(),
        Some(downloads.as_path())
    );
}
