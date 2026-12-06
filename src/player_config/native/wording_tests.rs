use super::*;
use backend::tests::FakeBackend;

#[test]
fn welcome_explains_full_copy_requirement_and_patch_only_recovery() {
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
            replies: [MessageDialogResult::Cancel].into(),
            ..Default::default()
        },
    };
    assert!(ui.pick_folder().is_none());
    let message = &ui.backend.messages[0].description;
    assert!(message.contains("own full copy"));
    assert!(message.contains("1.4 patch alone is not a full game"));
    assert!(message.contains("find your own first"));
    assert!(message.contains("no installer will run"));
    // Windows adds a "Yes: ... No: ..." explanation; its dialog does not wrap narrow.
    if !cfg!(windows) {
        assert!(
            crate::player_config::problem::tests_support::lines(message, 28) <= 14,
            "{message}"
        );
    }
}
#[test]
fn optional_patch_names_version_and_format_and_allows_the_existing_copy() {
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
            replies: [MessageDialogResult::No].into(),
            ..Default::default()
        },
    };
    assert!(matches!(
        ui.pick_patch("Invented installed folder"),
        PatchChoice::Skip
    ));
    let message = &ui.backend.messages[0].description;
    assert!(message.contains("1.4 patch (.exe)"));
    // Windows adds a "Yes: ... No: ..." explanation; its dialog does not wrap narrow.
    if !cfg!(windows) {
        assert!(
            crate::player_config::problem::tests_support::lines(message, 28) <= 14,
            "{message}"
        );
    }
    assert!(message.contains("without running"));
    assert!(message.contains("Skip patch to use your current copy"));
    assert!(!message.contains("payload"));
    assert!(ui.backend.pickers.is_empty());
}
