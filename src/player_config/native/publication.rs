//! Keep prepared data if a failed save may already have published its paths.
use super::Config;
use std::{fs, io, path::Path};
pub(super) const UNCERTAIN: &str = "Setup could not confirm its saved settings.";
pub(super) fn references(file: &Path, root: &Path) -> bool {
    match fs::read(file) {
        Ok(bytes) => serde_json::from_slice::<Config>(&bytes).map_or(true, |config| {
            config
                .game
                .is_some_and(|game| game.assets.starts_with(root))
        }),
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        // If readback fails, removing a potentially referenced copy is unsafe.
        Err(_) => true,
    }
}
pub(super) fn must_retain(file: &Path, root: &Path, reason: &str) -> bool {
    // Preserve the commit-boundary signal even if another settings writer has
    // replaced the file since publication. A nested patch failure already
    // retained its own copy; it does not establish publication of a disc base.
    (!reason.starts_with(UNCERTAIN)
        && reason.contains("File published, but storage durability could not be confirmed"))
        || references(file, root)
}
pub(super) fn error(reason: &str) -> String {
    format!(
        "{UNCERTAIN} The copied game files were kept because the saved settings may use them. Close and reopen OpenMT2001 to check setup again.\n\nDetails: {reason}"
    )
}
#[cfg(test)]
mod tests {
    use super::super::GamePaths;
    use super::*;
    #[test]
    fn only_unreferenced_data_with_a_readable_config_can_be_discarded() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("settings.json");
        let root = temp.path().join("prepared game");
        assert!(!references(&file, &root));
        let mut config = Config {
            game: Some(GamePaths {
                assets: root.clone(),
                ..GamePaths::default()
            }),
            ..Config::default()
        };
        fs::write(&file, serde_json::to_vec(&config).unwrap()).unwrap();
        assert!(references(&file, &root));
        config.game.as_mut().unwrap().assets = temp.path().join("other game");
        fs::write(&file, serde_json::to_vec(&config).unwrap()).unwrap();
        assert!(!references(&file, &root));
        fs::write(&file, b"Jr8_hM4_u2").unwrap();
        assert!(references(&file, &root));
        assert!(references(temp.path(), &root));
    }
    #[test]
    fn publication_signal_survives_a_concurrent_settings_replacement() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("settings.json");
        fs::write(&file, serde_json::to_vec(&Config::default()).unwrap()).unwrap();
        let root = temp.path().join("prepared game");
        assert!(!references(&file, &root));
        assert!(must_retain(
            &file,
            &root,
            "File published, but storage durability could not be confirmed: injected failure"
        ));
        assert!(!must_retain(
            &file,
            &root,
            &error("nested patch already retained")
        ));
    }
    #[test]
    fn uncertain_save_explains_that_files_were_kept_and_how_to_retry() {
        let message = error("invented disk failure");
        assert!(message.starts_with(UNCERTAIN));
        assert!(message.contains("files were kept"));
        assert!(message.contains("reopen OpenMT2001"));
        assert!(message.contains("invented disk failure"));
    }
}
