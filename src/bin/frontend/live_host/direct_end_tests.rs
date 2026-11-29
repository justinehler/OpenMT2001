use super::*;
use level_script::Hooks as _;
use openmt2001::level_catalog::{Labels, Registration};

struct Scratch(std::path::PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = openmt2001::fixtures::scratch("DIRECT_END").join(format!(
            "direct-end-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}
fn catalog(id: i32) -> Catalog {
    let mut catalog = Catalog::default();
    for id in [id, id + 1, 200010] {
        catalog
            .register(
                Registration {
                    id,
                    directory: b"test".to_vec(),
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
    catalog.selected = Some(0);
    catalog.difficulty = 2;
    catalog
}
/// Actual Lua End coercion, retained command queue and Host End consumer.
/// Unrelated world geometry is unnecessary for these progression/menu cases.
fn command(host: &mut Host, source: &str) {
    let mut vm = openmt2001::lua4::Runtime::new().unwrap();
    vm.register_coerced("C_ResultEnd", 707, "E").unwrap();
    vm.execute("Game table", b"Game={}", &mut |_, _| Ok(None))
        .unwrap();
    vm.alias_function("Game", "End", "C_ResultEnd").unwrap();
    let mut hooks = openmt2001::session::Hooks::new();
    vm.execute("direct End", source.as_bytes(), &mut |id, args| {
        assert_eq!(id, 707);
        hooks.command(level_script::Command::ResultEnd, args)?;
        Ok(None)
    })
    .unwrap();
    for (command, args) in &hooks.commands {
        assert!(matches!(command, level_script::Command::ResultEnd));
        host.observe_direct_end(args);
    }
}
fn stats() -> openmt2001::stats_panel::State {
    openmt2001::stats_panel::State::show(0, false, 2).unwrap()
}

#[test]
fn direct_end_routes_each_offline_origin_and_counts_only_completed_attempts() {
    for (id, option, target) in [
        (100001, 0, ResultMenu::Tutorials),
        (200001, 0, ResultMenu::Scenarios),
        (500001, 3, ResultMenu::Main), // actual offline Custom start option
        (400001, 1, ResultMenu::Main), // offline Skirmish
        (500001, 0, ResultMenu::Custom), // native mode-0 Custom branch
    ] {
        for completed in [false, true] {
            let scratch = Scratch::new();
            let path = scratch.0.join("played.lua");
            let mut catalog = catalog(id);
            let mut host = Host::new([0.; 3]);
            host.direct_end.bind(&catalog, 2, Some(&path), option);
            command(
                &mut host,
                if completed {
                    "Game.End(1,1)"
                } else {
                    "Game.End(0,1)"
                },
            );
            host.finish_direct_end(&mut catalog, Some(stats())).unwrap();
            let tutorial = id == 100001;
            assert_eq!(
                catalog.levels[0].attempts(),
                u32::from(completed && !tutorial)
            );
            assert_eq!(catalog.levels[0].completed(), [false, false, completed]);
            if completed && !tutorial {
                assert_eq!(host.result_review(&catalog), Some(ResultReview::Statistics));
                let mut pause = openmt2001::pause::State::default();
                host.close_statistics(&mut pause, &mut []).unwrap();
            }
            let target = if completed && !tutorial {
                if matches!(id, 200001 | 400001) {
                    ResultMenu::Scenarios
                } else {
                    ResultMenu::Main
                }
            } else {
                target
            };
            assert_eq!(
                host.result_review(&catalog),
                Some(ResultReview::Menu(target))
            );
            let mut reopened = catalog.clone();
            openmt2001::campaign_store::load_progress(&mut reopened, &path).unwrap();
            assert_eq!(reopened.levels[0].attempts(), catalog.levels[0].attempts());
            assert_eq!(
                reopened.levels[0].completed(),
                catalog.levels[0].completed()
            );
        }
    }
}

#[test]
fn direct_end_awards_once_to_launch_registration_difficulty_and_profile() {
    let scratch = Scratch::new();
    let profile = scratch.0.join("played.lua");
    let other = scratch.0.join("other.lua");
    let mut catalog = catalog(200001);
    let mut host = Host::new([0.; 3]);
    host.direct_end.bind(&catalog, 2, Some(&profile), 0);
    catalog.selected = Some(2);
    catalog.difficulty = 0;
    host.direct_end.bind(&catalog, 0, Some(&other), 3);
    command(&mut host, "Game.End(1,1); Game.End(1,2)");
    host.finish_direct_end(&mut catalog, Some(stats())).unwrap();
    command(&mut host, "Game.End(1,1)");
    host.finish_direct_end(&mut catalog, Some(stats())).unwrap();
    assert_eq!(catalog.levels[0].attempts(), 1);
    assert_eq!(catalog.levels[0].completed(), [false, false, true]);
    assert!(catalog.levels[1].unlocked());
    assert_eq!(catalog.levels[2].attempts(), 0);
    assert_eq!(catalog.levels[2].completed(), [false; 3]);
    assert_eq!((catalog.selected, catalog.difficulty), (Some(2), 0));
    assert!(profile.exists());
    assert!(!other.exists());
}

#[test]
fn direct_end_non_winning_secondary_counts_attempt_without_awarding_win() {
    for secondary in [-1, 0, 2, 3] {
        let mut catalog = catalog(200001);
        let mut host = Host::new([0.; 3]);
        host.direct_end.bind(&catalog, 2, None, 0);
        command(&mut host, &format!("Game.End(1,{secondary})"));
        host.finish_direct_end(&mut catalog, Some(stats())).unwrap();
        assert_eq!(catalog.levels[0].attempts(), 1);
        assert_eq!(catalog.levels[0].completed(), [false; 3]);
        assert!(!catalog.levels[1].unlocked());
    }
    // Tutorials ignore the secondary argument (4ba2bb).
    let mut catalog = catalog(100001);
    let mut host = Host::new([0.; 3]);
    host.direct_end.bind(&catalog, 2, None, 0);
    command(&mut host, "Game.End(1,2)");
    host.finish_direct_end(&mut catalog, None).unwrap();
    assert_eq!(catalog.levels[0].completed(), [false, false, true]);
    assert_eq!(catalog.levels[0].attempts(), 0);
}

#[test]
fn direct_end_failed_persistence_retains_award_and_original_request() {
    let scratch = Scratch::new();
    let parent = scratch.0.join("blocked");
    std::fs::write(&parent, b"file").unwrap();
    let mut catalog = catalog(200001);
    let mut host = Host::new([0.; 3]);
    host.direct_end
        .bind(&catalog, 2, Some(&parent.join("profile.lua")), 0);
    command(&mut host, "Game.End(1,1)");
    assert!(host.finish_direct_end(&mut catalog, Some(stats())).is_err());
    assert!(host.direct_end.applied);
    assert!(!host.result_completed);
    assert_eq!(catalog.levels[0].attempts(), 1);
    command(&mut host, "Game.End(0,0)");
    assert!(host.finish_direct_end(&mut catalog, Some(stats())).is_err());
    assert_eq!(catalog.levels[0].attempts(), 1);
    std::fs::remove_file(&parent).unwrap();
    std::fs::create_dir(&parent).unwrap();
    host.finish_direct_end(&mut catalog, Some(stats())).unwrap();
    assert_eq!(catalog.levels[0].attempts(), 1);
    assert!(host.result_completed);
}
