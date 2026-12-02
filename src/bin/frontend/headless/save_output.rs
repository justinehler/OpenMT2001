//! Publication shared by final saves, checkpoints and exported autosaves.
use std::path::Path;

pub(super) fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    openmt2001::durable_write::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

pub(super) fn copy(source: &Path, destination: &Path) -> Result<(), String> {
    let bytes = std::fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?;
    write(destination, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn headless_outputs_preserve_existing_saves_when_storage_is_busy() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("invented.sav");
        let source = root.path().join("export.sav");
        std::fs::write(&target, b"invented previous save").unwrap();
        std::fs::write(&source, b"invented exported save").unwrap();
        let stage = openmt2001::durable_write::PreparedWrite::new(&target).unwrap();
        assert!(write(&target, b"invented new save").is_err());
        assert!(copy(&source, &target).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"invented previous save");
        drop(stage);
        write(&target, b"invented new save").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"invented new save");
        copy(&source, &target).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"invented exported save");
    }
    #[test]
    fn headless_outputs_refuse_supplied_source_trees_and_missing_descendants() {
        let root = tempfile::tempdir().unwrap();
        let input = root.path().join("source");
        std::fs::create_dir(&input).unwrap();
        let target = input.join("invented.sav");
        let source = root.path().join("export.sav");
        std::fs::write(&target, b"invented input").unwrap();
        std::fs::write(&source, b"invented output").unwrap();
        openmt2001::durable_write::source_paths::protect(std::slice::from_ref(&input)).unwrap();
        assert!(write(&target, b"invented new save").is_err());
        assert!(copy(&source, &target).is_err());
        assert!(write(&input.join("new/checkpoint.sav"), b"invented").is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"invented input");
        assert!(!input.join("new").exists());
    }
}
