//! Typed V2-owned preference; never import or modify original settings.lua.
use std::{
    fs,
    path::{Path, PathBuf},
};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Token(u8);
impl Token {
    pub fn new(value: usize) -> Result<Self, String> {
        if value < 10 {
            Ok(Self(value as u8))
        } else {
            Err("Invalid preferred token".into())
        }
    }
    pub fn index(self) -> usize {
        self.0 as usize
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        match fs::read(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
            Ok(b) if b.len() == 9 && &b[..8] == b"MTTOK001" => Self::new(b[8] as usize),
            Ok(_) => Err("Invalid V2 preferred token file".into()),
        }
    }
    pub fn save(self, path: &Path) -> Result<(), String> {
        openmt2001::user_files::check_writable(path)?;
        openmt2001::durable_write::create_directories(
            path.parent().ok_or("Token directory missing")?,
        )
        .map_err(|e| e.to_string())?;
        let mut bytes = b"MTTOK001".to_vec();
        bytes.push(self.0);
        openmt2001::durable_write::write(path, &bytes).map_err(|e| e.to_string())
    }
}
/// The player's token as the front end opens it. A token file that cannot be
/// read is kept under another name and the first token is used; the second
/// value is the notice that says so.
pub fn load_or_keep(path: &Path) -> (usize, Option<String>) {
    match Token::load(path) {
        Ok(token) => (token.index(), None),
        Err(reason) => {
            eprintln!(
                "Preferred token {} cannot be used: {reason}",
                path.display()
            );
            let kept = openmt2001::user_files::keep_or_block(path);
            let notice = openmt2001::user_files::player_file_damaged(
                path,
                "token choice",
                "the first token is used",
                &kept,
            );
            (0, Some(notice))
        }
    }
}
pub fn path(root: &Path, name: &[u8]) -> PathBuf {
    let key = crate::campaign_store::profile_path(root, name);
    root.join("tokens")
        .join(key.file_stem().unwrap())
        .with_extension("bin")
}
/// Original profile defaults (4c1c50) restore PreferredCharacter to zero.
pub fn reset(root: &Path, name: &[u8]) -> Result<(), String> {
    Token::default().save(&path(root, name))
}
pub fn clear(root: &Path, name: &[u8]) -> Result<(), String> {
    match fs::remove_file(path(root, name)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_damaged_token_file_is_kept_and_the_first_token_used() {
        let scratch_root = openmt2001::fixtures::ScratchDirectory::new("PREFERRED_TOKEN_DAMAGED");
        let file = path(&scratch_root.0, b"Ann");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        for bytes in [vec![1u8, 2, 3], Vec::new(), b"MTTOK001\x63".to_vec()] {
            fs::write(&file, &bytes).unwrap();
            let (token, notice) = load_or_keep(&file);
            assert_eq!(token, 0);
            let notice = notice.unwrap();
            assert!(notice.contains("token choice file"), "{notice}");
            assert!(notice.contains(".damaged"), "{notice}");
            assert!(!file.exists());
            let moved = file.with_extension("bin.damaged");
            assert_eq!(fs::read(&moved).unwrap(), bytes);
            fs::remove_file(moved).unwrap();
        }
        Token::new(4).unwrap().save(&file).unwrap();
        assert_eq!(load_or_keep(&file), (4, None));
    }

    #[test]
    fn persistence_isolation_cleanup_and_default() {
        let scratch_root = openmt2001::fixtures::ScratchDirectory::new("PREFERRED_TOKEN");
        let root = scratch_root.0.clone();
        let a = path(&root, b"A");
        let b = path(&root, b"B");
        assert_eq!(Token::load(&a).unwrap().index(), 0);
        Token::new(3).unwrap().save(&a).unwrap();
        assert_eq!(Token::load(&a).unwrap().index(), 3);
        assert_eq!(Token::load(&b).unwrap().index(), 0);
        Token::new(7).unwrap().save(&b).unwrap();
        assert_eq!(Token::load(&a).unwrap().index(), 3);
        reset(&root, b"A").unwrap();
        assert_eq!(Token::load(&a).unwrap().index(), 0);
        assert_eq!(Token::load(&b).unwrap().index(), 7);
        clear(&root, b"A").unwrap();
        assert_eq!(Token::load(&a).unwrap().index(), 0);
        assert_eq!(Token::load(&b).unwrap().index(), 7);
        assert!(Token::new(10).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
