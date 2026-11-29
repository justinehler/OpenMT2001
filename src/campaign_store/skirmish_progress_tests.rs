use super::*;
use crate::{
    level_catalog::{Labels, Registration},
    level_script::Command,
    outcome_notice::Sequence,
    session::result::ResultPresentation,
};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = crate::fixtures::scratch("SKIRMISH_PROGRESS").join(format!(
            "skirmish-progress-{}-{nonce}-{serial}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn catalog() -> Catalog {
    let mut catalog = Catalog::default();
    for id in [200001, 300000, 100001, 300001, 300002] {
        catalog
            .register(
                Registration {
                    id,
                    directory: format!("fixture{id}").into_bytes(),
                    labels: Labels::Literal {
                        title: vec![],
                        description: vec![],
                    },
                    checksum: 0,
                },
                false,
                true,
            )
            .unwrap();
    }
    catalog.reset_progress();
    catalog.set_level_info(200001, 4, [1, 0, 1]);
    assert!(catalog.select(300000, true));
    catalog.difficulty = 1;
    catalog
}

/// Drive the real fade controller, Lua callback, result-command consumer and
/// persistence boundary without original files or a graphical event loop.
fn finish_sequence(catalog: &mut Catalog, profile: &Path, sequence: Sequence) {
    let secondary = if sequence == Sequence::Lose { 2 } else { 1 };
    let mut result = ResultPresentation::new(sequence, (0, 1));
    let mut vm = crate::lua4::Runtime::new().unwrap();
    vm.register_coerced("ResultEnd", 707, "E").unwrap();
    vm.execute("synthetic result table", b"Game={}", &mut |_, _| Ok(None))
        .unwrap();
    vm.alias_function("Game", "End", "ResultEnd").unwrap();
    let source = format!("function CutSceneEnded() Game.End(1,{secondary}) end");
    vm.execute("synthetic result hub", source.as_bytes(), &mut |_, _| {
        panic!("result hub must wait for CutSceneEnded")
    })
    .unwrap();
    let before = fs::read(profile).ok();
    let mut applied = false;
    let mut controller = crate::result_controller::Controller::new(true, false, 0);
    for tick in 1..=186 {
        let ended = controller.tick(tick == 101);
        assert_eq!(ended, tick == 186);
        if ended {
            vm.call("CutSceneEnded", &[], &mut |id, args| {
                assert_eq!(id, 707);
                result.apply(&Command::ResultEnd, args)?;
                Ok(None)
            })
            .unwrap();
        }
        let committed = commit_result(
            catalog,
            Some(profile),
            &mut applied,
            sequence,
            result.end_requested,
        );
        if ended {
            committed.unwrap();
        } else {
            assert!(committed.is_err());
            assert_eq!(fs::read(profile).ok(), before);
            assert!(!applied);
        }
    }
    let saved = fs::read(profile).unwrap();
    commit_result(
        catalog,
        Some(profile),
        &mut applied,
        sequence,
        result.end_requested,
    )
    .unwrap();
    assert_eq!(fs::read(profile).unwrap(), saved);
}

#[test]
fn skirmish_result_sequence_persists_win_then_loss_in_selected_profile() {
    let scratch = Scratch::new();
    let profile = profile_path(&scratch.0, b"Selected profile");
    let save_root = crate::save_menu::selected_profile_root(&scratch.0, b"Selected profile");
    // The offline worker uses this identity even if the roster name is edited.
    let destination = crate::save_menu::progress_for_profile_root(&scratch.0, &save_root).unwrap();
    assert_eq!(destination, profile);
    let mut catalog = catalog();
    let campaign_before = catalog.levels[0].clone();
    finish_sequence(&mut catalog, &destination, Sequence::Win);
    let mut reopened = catalog.clone();
    load_progress(&mut reopened, &profile).unwrap();
    let played = &reopened.levels[reopened.find(300000).unwrap()];
    assert_eq!(played.attempts(), 1);
    assert_eq!(played.completed(), [false, true, false]);
    assert!(played.unlocked());
    // 0x48db50 skips the intervening tutorial when unlocking the successor.
    assert!(reopened.levels[reopened.find(300001).unwrap()].unlocked());
    assert!(!reopened.levels[reopened.find(300002).unwrap()].unlocked());
    assert_eq!(reopened.levels[0], campaign_before);
    assert!(reopened.select(300000, true));
    reopened.difficulty = 2;
    finish_sequence(&mut reopened, &destination, Sequence::Lose);
    load_progress(&mut catalog, &profile).unwrap();
    let played = &catalog.levels[catalog.find(300000).unwrap()];
    assert_eq!(played.attempts(), 2);
    assert_eq!(played.completed(), [false, true, false]);
    assert_eq!(catalog.levels[0], campaign_before);
    assert!(!profile_path(&scratch.0, b"Edited roster name").exists());
}

#[test]
fn skirmish_loss_records_attempt_without_completion_or_unlocking_next() {
    let scratch = Scratch::new();
    let profile = profile_path(&scratch.0, b"Loss");
    let mut catalog = catalog();
    catalog.unlock(300000);
    finish_sequence(&mut catalog, &profile, Sequence::Lose);
    let mut reopened = catalog.clone();
    load_progress(&mut reopened, &profile).unwrap();
    let played = &reopened.levels[reopened.find(300000).unwrap()];
    assert_eq!(played.attempts(), 1);
    assert_eq!(played.completed(), [false; 3]);
    assert!(!reopened.levels[reopened.find(300001).unwrap()].unlocked());
}

#[test]
fn skirmish_loss_on_locked_registration_keeps_original_profile_filter() {
    let scratch = Scratch::new();
    let profile = profile_path(&scratch.0, b"Locked loss");
    let mut catalog = catalog();
    finish_sequence(&mut catalog, &profile, Sequence::Lose);
    assert_eq!(catalog.selected_level().unwrap().attempts(), 1);
    // 0x4c244f writes only unlocked non-tutorial rows, even after a loss.
    let mut reopened = catalog.clone();
    load_progress(&mut reopened, &profile).unwrap();
    assert_eq!(reopened.selected_level().unwrap().attempts(), 0);
    assert!(!reopened.selected_level().unwrap().unlocked());
}

#[test]
#[ignore = "requires original executable, scripts and original SAVE_ONE sibling settings.lua"]
fn skirmish_written_rows_match_original_profile_format() {
    let executable = fs::read(crate::fixtures::path("EXE")).unwrap();
    let image = PeImage::parse(&executable).unwrap();
    let mut catalog = load_catalog(&image, &crate::fixtures::path("ORIGINAL_SCRIPTS")).unwrap();
    // This is the original game's profile bundled alongside its captured save,
    // not the NATURAL_WIN_PROFILE fixture produced by the earlier engine.
    let original_profile = crate::fixtures::path("SAVE_ONE")
        .parent()
        .unwrap()
        .join("settings.lua");
    load_progress(&mut catalog, &original_profile).unwrap();
    let original = fs::read_to_string(original_profile).unwrap();
    let original_rows: Vec<_> = original
        .lines()
        .filter(|line| line.starts_with("SetLevelInfo("))
        .collect();
    let reference = catalog
        .levels
        .iter()
        .find(|level| {
            !level.tutorial()
                && level.attempts() == 1
                && level.completed().iter().filter(|&&v| v).count() == 1
        })
        .unwrap();
    let reference_id = reference.id();
    let difficulty = reference.completed().iter().position(|&v| v).unwrap();
    let skirmish_id = catalog
        .levels
        .iter()
        .find(|l| !l.single_player())
        .unwrap()
        .id();
    assert!(catalog.select(skirmish_id, true));
    catalog.difficulty = difficulty as u32;
    let scratch = Scratch::new();
    let profile = profile_path(&scratch.0, b"Original format comparison");
    finish_sequence(&mut catalog, &profile, Sequence::Win);
    let written = fs::read_to_string(&profile).unwrap();
    for row in &original_rows {
        assert!(written.lines().any(|line| line == *row));
    }
    // No supplied original profile contains a completed Skirmish row. Compare
    // its format to the original's captured win row, changing only the ID.
    let skirmish_prefix = format!("SetLevelInfo({skirmish_id},");
    let reference_prefix = format!("SetLevelInfo({reference_id},");
    let row = written
        .lines()
        .find(|line| line.starts_with(&skirmish_prefix))
        .unwrap();
    let comparable = row.replacen(&skirmish_prefix, &reference_prefix, 1);
    assert!(original_rows.contains(&comparable.as_str()));
}
