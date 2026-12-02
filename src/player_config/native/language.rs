//! Language choices are selected from the detected set, never a folder picker.
use super::{
    GamePaths, MessageButtons, MessageDialogResult,
    backend::{Backend, MessageDialog},
};
use std::path::Path;

fn label(folder: &Path) -> String {
    folder
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into()
}
pub(super) fn select(backend: &mut impl Backend, paths: &mut GamePaths) -> bool {
    let choices = super::language_choices(paths);
    if choices.len() <= 1 {
        return true;
    }
    let mut selected = choices
        .iter()
        .position(|path| *path == paths.language)
        .unwrap_or(0);
    loop {
        let current = label(&choices[selected]);
        let use_current = format!("Use {current}");
        let languages = choices
            .iter()
            .map(|path| format!("• {}", label(path)))
            .collect::<Vec<_>>()
            .join("\n");
        match MessageDialog::new().set_title("OpenMT2001 language")
            .set_description(format!("Available languages:\n{languages}\n\nSelected: {current}. Choose Next language to change the selection, or Back to game files to choose a different copy."))
            .set_buttons(MessageButtons::YesNoCancelCustom(use_current.clone(), "Next language".into(), "Back to game files".into())).show(backend) {
                MessageDialogResult::Custom(choice) if choice == use_current => { paths.language = choices[selected].clone(); return true; }
                MessageDialogResult::Custom(choice) if choice == "Next language" => selected = (selected + 1) % choices.len(),
                _ => return false,
            }
    }
}
#[cfg(test)]
mod tests {
    use super::super::backend::tests::FakeBackend;
    use super::*;
    #[test]
    fn language_changes_stay_in_the_detected_list_without_a_file_picker() {
        let temp = tempfile::tempdir().unwrap();
        for code in ["f", "usa"] {
            std::fs::create_dir_all(temp.path().join("language").join(code)).unwrap();
        }
        let mut paths = GamePaths {
            assets: temp.path().into(),
            language: temp.path().join("language/usa"),
            ..GamePaths::default()
        };
        let mut backend = FakeBackend {
            replies: [MessageDialogResult::No, MessageDialogResult::Yes].into(),
            ..Default::default()
        };
        assert!(select(&mut backend, &mut paths));
        assert_eq!(paths.language, temp.path().join("language/f"));
        assert_eq!(backend.messages.len(), 2);
        assert!(backend.pickers.is_empty());
        assert!(
            !backend.messages[0]
                .description
                .contains(&temp.path().display().to_string())
        );
    }
    #[test]
    fn back_preserves_the_language_and_never_opens_a_folder_picker() {
        let temp = tempfile::tempdir().unwrap();
        for code in ["f", "usa"] {
            std::fs::create_dir_all(temp.path().join("language").join(code)).unwrap();
        }
        let mut paths = GamePaths {
            assets: temp.path().into(),
            language: temp.path().join("language/usa"),
            ..GamePaths::default()
        };
        let before = paths.language.clone();
        let mut backend = FakeBackend {
            replies: [MessageDialogResult::Cancel].into(),
            ..Default::default()
        };
        assert!(!select(&mut backend, &mut paths));
        assert_eq!(paths.language, before);
        assert!(backend.pickers.is_empty());
    }
}
