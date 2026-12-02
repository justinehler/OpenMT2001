use super::*;
use backend::tests::FakeBackend;

#[test]
fn installed_setup_reports_checking_phases_through_the_fake_backend() {
    let temp = tempfile::tempdir().unwrap();
    let source = super::super::discovery::tests::tree(&temp.path().join("invented game"));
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
        backend: FakeBackend {
            replies: [
                MessageDialogResult::Yes,
                MessageDialogResult::No,
                MessageDialogResult::Yes,
            ]
            .into(),
            picks: [Some(source.assets)].into(),
            ..Default::default()
        },
    };
    assert!(
        resolve_setup_at(
            true,
            &temp.path().join("engine/config.json"),
            GamePaths::default(),
            &mut ui
        )
        .unwrap()
        .is_some()
    );
    assert_eq!(
        ui.backend.statuses,
        [
            "Checking the selected game files",
            "Checking files for the setup report",
            "Checking game files before starting"
        ]
    );
}
#[test]
fn patch_planning_reports_a_status_before_reading_the_patch() {
    let temp = tempfile::tempdir().unwrap();
    let source = super::super::discovery::tests::tree(&temp.path().join("invented game"));
    let patch = temp.path().join("invalid patch.exe");
    std::fs::write(&patch, b"Qz7_yM2_n9").unwrap();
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
        backend: FakeBackend {
            replies: [
                MessageDialogResult::Yes,
                MessageDialogResult::Yes,
                MessageDialogResult::Cancel,
            ]
            .into(),
            picks: [Some(source.assets), Some(patch)].into(),
            ..Default::default()
        },
    };
    assert!(
        resolve_setup_at(
            true,
            &temp.path().join("engine/config.json"),
            GamePaths::default(),
            &mut ui
        )
        .unwrap()
        .is_none()
    );
    assert_eq!(
        ui.backend.statuses,
        [
            "Checking the selected game files",
            "Checking the selected patch"
        ]
    );
}
