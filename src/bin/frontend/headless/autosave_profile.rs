//! Disposable save authority for local simulations. No player profile is read
//! or selected, and exported autosaves are copies outside this directory.
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) struct Profile(PathBuf);

impl Profile {
    pub(super) fn bind(
        host: &mut crate::live_host::Host,
        saved_cameras: Option<[[u8; 196]; 2]>,
    ) -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let profile = loop {
            let root = std::env::temp_dir().join(format!(
                "openmt-headless-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let directory = std::fs::DirBuilder::new();
            #[cfg(unix)]
            let mut directory = directory;
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                directory.mode(0o700);
            }
            match directory.create(&root) {
                Ok(()) => break Self(root),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(format!("Headless autosave profile: {error}")),
            }
        };
        // There is no camera owner in this harness. Imported saves keep both
        // raw records; a fresh city keeps the overview it starts with.
        let cameras = match saved_cameras {
            Some(records) => records,
            None => openmt2001::save_menu::camera_records::fresh_city()?,
        };
        host.fixed_save_cameras = Some((cameras, 0));
        host.autosave_profile_root = Some(openmt2001::save_menu::selected_profile_root(
            &profile.0,
            b"Headless",
        ));
        Ok(profile)
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.0) {
            eprintln!("Cannot remove headless autosave profile: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_runs_have_separate_profiles_and_remove_their_saves() {
        let mut first = crate::live_host::Host::new([0.; 3]);
        let mut second = crate::live_host::Host::new([0.; 3]);
        let a = Profile::bind(&mut first, None).unwrap();
        let b = Profile::bind(&mut second, None).unwrap();
        let root = first.autosave_profile_root.as_ref().unwrap();
        assert!(root.starts_with(&a.0));
        assert_ne!(first.autosave_profile_root, second.autosave_profile_root);
        assert_eq!(first.fixed_save_cameras, second.fixed_save_cameras);
        let saves = root.join("saves");
        std::fs::create_dir_all(&saves).unwrap();
        std::fs::write(saves.join("autosave.sav"), b"private test output").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&a.0).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }
        let path = a.0.clone();
        drop(a);
        assert!(!path.exists());
        assert!(b.0.exists());
    }

    #[test]
    fn fresh_runs_save_the_city_start_overview() {
        let mut host = crate::live_host::Host::new([0.; 3]);
        let _profile = Profile::bind(&mut host, None).unwrap();
        let (records, mode) = host.fixed_save_cameras.unwrap();
        assert_eq!(mode, 0);
        for row in records {
            let triple = |at: usize| {
                std::array::from_fn::<f32, 3, _>(|i| {
                    f32::from_le_bytes(row[at + 4 * i..at + 4 * i + 4].try_into().unwrap())
                })
            };
            assert_eq!(row[..4], 6u32.to_le_bytes());
            // Current, wanted and sampled eye and look-at, then up. The view
            // itself is checked against the windowed start in intro::tests.
            for at in [0x34, 0x4c] {
                assert_eq!(triple(at), triple(0x04), "{at:#x}");
            }
            for at in [0x40, 0x58] {
                assert_eq!(triple(at), triple(0x10), "{at:#x}");
            }
            assert_ne!(triple(0x04), triple(0x10));
            assert_eq!(triple(0x64), [0., 1., 0.]);
        }
    }

    #[test]
    fn loaded_runs_preserve_every_camera_byte() {
        let mut host = crate::live_host::Host::new([0.; 3]);
        let records = [[0xa5; 196], [0x5a; 196]];
        let _profile = Profile::bind(&mut host, Some(records)).unwrap();
        assert_eq!(host.fixed_save_cameras, Some((records, 0)));
    }
}
