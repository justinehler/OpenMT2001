//! Every layout here is built from invented files under a scratch folder. The
//! Windows and macOS lists are exercised on whatever host runs the tests; they
//! have never run against a real Windows or macOS machine.
use super::{
    environment::{
        Drive, DriveKind, Mount, Os, is_network, parse_macos_mount, parse_proc_mounts,
        parse_user_dirs, places, wine_install_path, wine_split_path,
    },
    *,
};
use crate::player_config::{
    disc::tests::{synthetic, synthetic_iso},
    discovery::tests::tree,
};
use std::{fs, time::Duration};

const UNRELATED_SECTION: &str = "[Invented\\\\Section]\n\"PATH\"=\"C:\\\\x\"\n";

fn game(folder: &Path) {
    fs::create_dir_all(folder).unwrap();
    tree(folder);
}
fn disc(folder: &Path) {
    fs::create_dir_all(folder).unwrap();
    synthetic(folder);
}
/// An image of the invented disc, written into `folder`.
fn image(folder: &Path, name: &str, scratch: &Path) {
    let source = scratch.join(format!("disc-for-{name}"));
    disc(&source);
    fs::create_dir_all(folder).unwrap();
    synthetic_iso(&source, &folder.join(name));
    fs::remove_dir_all(source).unwrap();
}
fn limits() -> Limits {
    Limits {
        budget: Duration::from_secs(120),
        // The invented images are a few kilobytes.
        image_bytes: 1..=u64::MAX,
        ..Limits::default()
    }
}
fn run(env: &Environment, limits: &Limits) -> (Vec<Candidate>, Walked) {
    search(env, limits, &AtomicBool::new(false))
}
fn real(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap()
}
fn summary(found: &[Candidate]) -> Vec<(Source, PathBuf)> {
    found.iter().map(|c| (c.source, c.path.clone())).collect()
}
#[cfg(unix)]
fn linux(root: &Path) -> Environment {
    let mut env = Environment::empty(Os::Linux, root);
    env.home = Some(root.join("home/ann"));
    env.user = Some("ann".into());
    fs::create_dir_all(env.home.as_ref().unwrap()).unwrap();
    env
}

#[cfg(unix)]
#[test]
fn linux_finds_wine_prefix_disc_and_image_and_ranks_them() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let env = linux(root);
    let home = env.home.clone().unwrap();
    let installed =
        home.join(".wine/drive_c/Program Files (x86)/Infogrames Interactive/Monopoly Tycoon");
    game(&installed);
    disc(&root.join("run/media/ann/MT_DISC"));
    image(&home.join("Downloads"), "any-name.iso", root);
    // Look-alikes that fail the chooser's checks are not offered.
    fs::write(home.join("Downloads/notes.iso"), vec![7u8; 5000]).unwrap();
    let broken = home.join("Documents/Monopoly Tycoon");
    game(&broken);
    fs::remove_file(broken.join("language/usa/tycoon.bin")).unwrap();
    fs::create_dir_all(home.join("Desktop/Monopoly Tycoon Notes")).unwrap();

    let (found, outcome) = run(&env, &limits());
    assert!(outcome.complete);
    assert_eq!(
        summary(&found),
        [
            (Source::Installed, real(&installed)),
            (
                Source::DiscFolder,
                real(&root.join("run/media/ann/MT_DISC"))
            ),
            (
                Source::DiscImage,
                real(&home.join("Downloads/any-name.iso"))
            ),
        ]
    );
    // What is offered is what the chooser would accept for the same path.
    for candidate in &found {
        assert!(crate::player_config::disc::detect(&candidate.path).is_ok());
    }
}

#[cfg(unix)]
#[test]
fn linux_finds_lutris_style_prefix_steam_folder_and_custom_registry_folder() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let env = linux(root);
    let home = env.home.clone().unwrap();
    let steam = home.join(".steam/steam/steamapps/common/Monopoly Tycoon");
    game(&steam);
    let lutris = home.join("Games/mt/drive_c/GOG Games/Monopoly Tycoon");
    game(&lutris);
    // The installer recorded a folder whose name says nothing about the game.
    let prefix = home.join(".local/share/wineprefixes/old");
    let custom = prefix.join("drive_c/Stuff/MT Game");
    game(&custom);
    fs::write(
        prefix.join("system.reg"),
        "[Software\\\\Wow6432Node\\\\Infogrames Interactive\\\\Monopoly Tycoon] 1795831485\n\"PATH\"=\"C:\\\\Stuff\\\\MT Game\"\n",
    )
    .unwrap();

    let (found, _) = run(&env, &limits());
    let paths: Vec<_> = found.iter().map(|c| c.path.clone()).collect();
    for expected in [&steam, &lutris, &custom] {
        assert!(paths.contains(&real(expected)), "missing {expected:?}");
    }
    assert_eq!(found.len(), 3);
}

/// `<prefix>/dosdevices/<letter>:` pointing at `target`, as Wine writes it.
#[cfg(unix)]
fn map_drive(prefix: &Path, letter: char, target: &Path) {
    fs::create_dir_all(prefix.join("drive_c")).unwrap();
    fs::create_dir_all(prefix.join("dosdevices")).unwrap();
    std::os::unix::fs::symlink(target, prefix.join("dosdevices").join(format!("{letter}:")))
        .unwrap();
}

#[cfg(unix)]
#[test]
fn linux_finds_a_game_on_another_wine_drive() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let env = linux(root);
    let home = env.home.clone().unwrap();
    // `D:` is a folder inside the prefix, reached by a relative link, with no
    // registry entry: the game sits in the drive's `Program Files`.
    let inside = home.join(".wine");
    map_drive(&inside, 'd', Path::new("../drive_d"));
    let on_d = inside.join("drive_d/Program Files/Infogrames Interactive/Monopoly Tycoon");
    game(&on_d);
    // `E:` is a games folder elsewhere, and the registry names a folder in it
    // that no program folder list would reach.
    let outside = home.join(".local/share/wineprefixes/games");
    let games_disk = root.join("data/games");
    map_drive(&outside, 'e', &games_disk);
    let on_e = games_disk.join("Stuff/MT Game");
    game(&on_e);
    fs::write(
        outside.join("system.reg"),
        "[Software\\Wow6432Node\\Infogrames Interactive\\Monopoly Tycoon] 1795831485\n\"PATH\"=\"E:\\\\Stuff\\\\MT Game\"\n",
    )
    .unwrap();
    // A game folder placed straight in the drive's top folder.
    let loose = root.join("data/loose");
    let third = home.join("Games/third");
    map_drive(&third, 'f', &loose);
    game(&loose.join(TITLE_FOLDER));
    // `Z:` is the whole file system: a copy under it is not searched.
    let system = home.join(".local/share/wineprefixes/system");
    map_drive(&system, 'z', root);
    game(&root.join("Program Files/Monopoly Tycoon"));

    let (found, outcome) = run(&env, &limits());
    assert!(outcome.complete);
    let paths: Vec<_> = found.iter().map(|c| c.path.clone()).collect();
    for expected in [&on_d, &on_e, &loose.join(TITLE_FOLDER)] {
        assert!(paths.contains(&real(expected)), "missing {expected:?}");
    }
    assert_eq!(found.len(), 3, "{paths:?}");
}

#[cfg(unix)]
#[test]
fn a_registry_folder_on_an_unmapped_drive_is_logged() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let env = linux(root);
    let home = env.home.clone().unwrap();
    let prefix = home.join(".wine");
    fs::create_dir_all(prefix.join("drive_c")).unwrap();
    fs::write(
        prefix.join("system.reg"),
        "[Software\\Infogrames Interactive\\Monopoly Tycoon] 1\n\"PATH\"=\"D:\\\\Games\\\\MT\"\n",
    )
    .unwrap();

    let (found, outcome) = run(&env, &limits());
    assert!(found.is_empty());
    let log = outcome.notes.join("\n");
    assert!(log.contains("the prefix has no drive D:"), "{log}");
    assert!(log.contains("D:\\Games\\MT"), "{log}");
}

#[cfg(unix)]
#[test]
fn network_mounts_are_never_read() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut env = linux(root);
    let share = root.join("mnt/nas");
    game(&share.join(TITLE_FOLDER));
    let local = root.join("mnt/usb");
    game(&local.join(TITLE_FOLDER));
    env.mounts = vec![
        Mount {
            point: real(&share),
            fs: "nfs4".into(),
        },
        Mount {
            point: real(&local),
            fs: "ext4".into(),
        },
    ];
    let (found, _) = run(&env, &limits());
    assert_eq!(
        summary(&found),
        [(Source::Installed, real(&local.join(TITLE_FOLDER)))]
    );
}

#[cfg(unix)]
#[test]
fn a_disc_mounted_anywhere_is_found_through_the_mount_table() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut env = linux(root);
    let elsewhere = root.join("srv/odd-place/cdrom");
    disc(&elsewhere);
    env.mounts = vec![Mount {
        point: elsewhere.clone(),
        fs: "iso9660".into(),
    }];
    let (found, _) = run(&env, &limits());
    assert_eq!(summary(&found), [(Source::DiscFolder, real(&elsewhere))]);
}

#[test]
fn windows_layout_covers_other_drives_the_registry_folder_discs_and_downloads() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut env = Environment::empty(Os::Windows, root);
    let profile = root.join("c/Users/ann");
    env.home = Some(profile.clone());
    env.vars
        .insert("ProgramFiles".into(), root.join("c/Program Files"));
    env.vars.insert(
        "ProgramFiles(x86)".into(),
        root.join("c/Program Files (x86)"),
    );
    env.drives = vec![
        Drive {
            root: root.join("c"),
            kind: DriveKind::Fixed,
        },
        Drive {
            root: root.join("d"),
            kind: DriveKind::Fixed,
        },
        Drive {
            root: root.join("e"),
            kind: DriveKind::Optical,
        },
        Drive {
            root: root.join("f"),
            kind: DriveKind::Optical,
        },
    ];
    env.registry = vec![root.join("c/Custom/Anything")];
    let on_c = root.join("c/Program Files (x86)/Infogrames Interactive/Monopoly Tycoon");
    let on_d = root.join("d/Program Files/Hasbro Interactive/Monopoly Tycoon");
    let games_d = root.join("d/Games/Monopoly Tycoon");
    let recorded = root.join("c/Custom/Anything");
    for folder in [&on_c, &on_d, &games_d, &recorded] {
        game(folder);
    }
    disc(&root.join("e"));
    // An empty optical drive is read as nothing.
    fs::create_dir_all(root.join("f")).unwrap();
    image(&profile.join("Downloads"), "mt.iso", root);

    let (found, outcome) = run(&env, &limits());
    assert!(outcome.complete);
    let sources: Vec<_> = found.iter().map(|c| c.source).collect();
    assert_eq!(
        sources,
        [
            Source::Installed,
            Source::Installed,
            Source::Installed,
            Source::Installed,
            Source::DiscFolder,
            Source::DiscImage
        ]
    );
    // Offer order follows the place order: the recorded folder first.
    assert_eq!(found[0].path, real(&recorded));
    let installed: Vec<_> = found[..4].iter().map(|c| c.path.clone()).collect();
    for expected in [&on_c, &on_d, &games_d] {
        assert!(installed.contains(&real(expected)));
    }
    // Disc folders are returned the way the chooser returns them: without
    // the `\\?\` form Windows gives canonical paths.
    assert_eq!(found[4].path, plain(real(&root.join("e"))));
    assert_eq!(
        found[5].path,
        plain(real(&profile.join("Downloads").join("mt.iso")))
    );
}

#[cfg(unix)]
#[test]
fn macos_layout_covers_applications_bottles_volumes_and_skips_links_and_shares() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut env = Environment::empty(Os::Mac, root);
    let home = root.join("Users/ann");
    env.home = Some(home.clone());
    let app = root.join("Applications/Monopoly Tycoon");
    let bottle = home.join(
        "Library/Application Support/CrossOver/Bottles/mt/drive_c/Program Files/Infogrames Interactive/Monopoly Tycoon",
    );
    game(&app);
    game(&bottle);
    disc(&root.join("Volumes/MT"));
    let share = root.join("Volumes/Share");
    game(&share.join(TITLE_FOLDER));
    // The startup disk appears in /Volumes as a link to `/`.
    std::os::unix::fs::symlink(root, root.join("Volumes/Macintosh HD")).unwrap();
    env.mounts = vec![
        Mount {
            point: real(&share),
            fs: "smbfs".into(),
        },
        Mount {
            point: real(&root.join("Volumes/MT")),
            fs: "cd9660".into(),
        },
    ];

    let (found, outcome) = run(&env, &limits());
    assert!(outcome.complete);
    assert_eq!(
        summary(&found),
        [
            (Source::Installed, real(&app)),
            (Source::Installed, real(&bottle)),
            (Source::DiscFolder, real(&root.join("Volumes/MT"))),
        ]
    );
    assert!(outcome.entries_read < 200, "{}", outcome.entries_read);
}

#[cfg(unix)]
#[test]
fn unix_place_lists_name_the_standard_locations() {
    let root = Path::new("/r");
    let mut linux = Environment::empty(Os::Linux, root);
    linux.home = Some("/home/ann".into());
    linux.user = Some("ann".into());
    linux.vars.insert("WINEPREFIX".into(), "/opt/pfx".into());
    let listed = places(&linux);
    for expected in [
        Place::Prefix("/opt/pfx".into()),
        Place::Prefix("/home/ann/.wine".into()),
        Place::Prefixes("/home/ann/.local/share/wineprefixes".into()),
        Place::Prefixes("/home/ann/Games".into()),
        Place::Programs {
            path: "/home/ann/.steam/steam/steamapps/common".into(),
            depth: 1,
        },
        Place::Volumes("/r/run/media/ann".into()),
        Place::Volumes("/r/media/ann".into()),
        Place::Volumes("/r/mnt".into()),
        Place::Loose {
            path: "/home/ann/Downloads".into(),
            depth: 2,
        },
        Place::Loose {
            path: "/home/ann/Desktop".into(),
            depth: 2,
        },
        Place::Loose {
            path: "/home/ann/Documents".into(),
            depth: 2,
        },
        Place::Loose {
            path: "/home/ann".into(),
            depth: 1,
        },
    ] {
        assert!(listed.contains(&expected), "{expected:?}");
    }

    let mut mac = Environment::empty(Os::Mac, root);
    mac.home = Some("/Users/ann".into());
    let listed = places(&mac);
    for expected in [
        Place::Programs {
            path: "/r/Applications".into(),
            depth: 2,
        },
        Place::Programs {
            path: "/Users/ann/Applications".into(),
            depth: 2,
        },
        Place::Volumes("/r/Volumes".into()),
        Place::Prefixes("/Users/ann/Library/Application Support/CrossOver/Bottles".into()),
    ] {
        assert!(listed.contains(&expected), "{expected:?}");
    }
}

#[test]
fn windows_place_list_names_the_standard_locations() {
    let mut windows = Environment::empty(Os::Windows, "");
    windows.home = Some("C:\\Users\\ann".into());
    windows
        .vars
        .insert("OneDrive".into(), "C:\\Users\\ann\\OneDrive".into());
    windows.drives = vec![
        Drive {
            root: "D:\\".into(),
            kind: DriveKind::Fixed,
        },
        Drive {
            root: "E:\\".into(),
            kind: DriveKind::Optical,
        },
    ];
    windows.registry = vec!["C:\\Games\\MT".into()];
    let listed = places(&windows);
    assert_eq!(listed[0], Place::Exact("C:\\Games\\MT".into()));
    for expected in [
        Place::Programs {
            path: Path::new("D:\\").join("Program Files (x86)"),
            depth: 2,
        },
        Place::Volume("E:\\".into()),
        Place::Loose {
            path: Path::new("C:\\Users\\ann").join("Downloads"),
            depth: 2,
        },
        Place::Loose {
            path: Path::new("C:\\Users\\ann\\OneDrive").join("Desktop"),
            depth: 2,
        },
    ] {
        assert!(listed.contains(&expected), "{expected:?}");
    }
    // A drive that is not the system drive is not searched twice as a volume.
    assert!(!listed.contains(&Place::Volume("D:\\".into())));
}

#[test]
fn mount_registry_and_folder_settings_parse_as_the_systems_write_them() {
    let mounts = parse_proc_mounts(
        "/dev/sr0 /run/media/ann/MT\\040DISC iso9660 ro,nosuid 0 0\nserver:/share /mnt/nas nfs4 rw 0 0\nbroken\n",
    );
    assert_eq!(
        mounts,
        [
            Mount {
                point: "/run/media/ann/MT DISC".into(),
                fs: "iso9660".into()
            },
            Mount {
                point: "/mnt/nas".into(),
                fs: "nfs4".into()
            }
        ]
    );
    let mac = parse_macos_mount(
        "/dev/disk3s1 on / (apfs, sealed, local, read-only)\n/dev/disk5 on /Volumes/MT DISC (cd9660, local, nodev, nosuid, read-only)\n//ann@nas/share on /Volumes/share (smbfs, nodev, nosuid, mounted by ann)\n",
    );
    assert_eq!(mac[1].point, Path::new("/Volumes/MT DISC"));
    assert_eq!(mac[1].fs, "cd9660");
    assert_eq!(mac[2].fs, "smbfs");
    assert!(is_network("smbfs") && is_network("nfs4") && is_network("fuse.sshfs"));
    assert!(!is_network("ext4") && !is_network("iso9660") && !is_network("exfat"));

    // Absolute on the host running the test, whichever separator it uses.
    let (home, outside) = if cfg!(windows) {
        (Path::new("C:\\home\\ann"), "C:\\etc")
    } else {
        (Path::new("/home/ann"), "/etc")
    };
    let dirs = parse_user_dirs(
        &format!(
            "# comment\nXDG_DOWNLOAD_DIR=\"$HOME/Téléchargements\"\nXDG_DESKTOP_DIR=\"{outside}\"\nXDG_DOCUMENTS_DIR=\"$HOME/../x\"\n"
        ),
        home,
    );
    assert_eq!(dirs[0], home.join("Téléchargements"));
    // Folders outside the home folder or climbing out of it are ignored; the
    // usual names stand in for them.
    assert!(dirs.contains(&home.join("Desktop")) && dirs.contains(&home.join("Documents")));
    assert!(!dirs.iter().any(|d| d.starts_with(outside)));

    let registry = "[Software\\\\Microsoft\\\\Other] 1\n\"PATH\"=\"C:\\\\no\"\n\n[Software\\\\Wow6432Node\\\\Infogrames Interactive\\\\Monopoly Tycoon] 2\n#time=1\n\"LANGUAGE\"=\"usa\"\n\"Path\"=\"C:\\\\Program Files (x86)\\\\Infogrames Interactive\\\\Monopoly Tycoon\"\n\n[Software\\\\Wow6432Node\\\\Infogrames Interactive\\\\Monopoly Tycoon\\\\1.00.000] 3\n\"PATH\"=\"C:\\\\wrong\"\n";
    assert_eq!(
        wine_install_path(registry).as_deref(),
        Some("C:\\Program Files (x86)\\Infogrames Interactive\\Monopoly Tycoon")
    );
    assert_eq!(wine_install_path(UNRELATED_SECTION), None);
    assert_eq!(
        wine_split_path("c:\\Games\\MT"),
        Some(('c', PathBuf::from("Games").join("MT")))
    );
    assert_eq!(
        wine_split_path("D:\\Games\\MT\\"),
        Some(('d', PathBuf::from("Games").join("MT")))
    );
    assert_eq!(wine_split_path("E:\\"), Some(('e', PathBuf::new())));
    assert_eq!(wine_split_path("C:\\..\\..\\etc"), None);
    assert_eq!(wine_split_path("C:\\a:b"), None);
    assert_eq!(wine_split_path("\\\\server\\share"), None);
    assert_eq!(wine_split_path("1:\\x"), None);
}

#[cfg(unix)]
#[test]
fn installed_games_setup_would_refuse_are_recorded_but_never_offered() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let env = linux(root);
    let home = env.home.clone().unwrap();
    let installed =
        home.join(".wine/drive_c/Program Files (x86)/Infogrames Interactive/Monopoly Tycoon");
    game(&installed);
    let only = |found: &[Candidate]| summary(found);

    // Complete: offered, as before.
    let (found, _) = run(&env, &limits());
    assert_eq!(only(&found), [(Source::Installed, real(&installed))]);
    assert!(found[0].missing.is_empty());

    // The scene folder is gone, as the Minimum setup type leaves it.
    fs::remove_dir_all(installed.join("max")).unwrap();
    let (found, outcome) = run(&env, &limits());
    assert_eq!(only(&found), [(Source::MinimumInstall, real(&installed))]);
    assert_eq!(found[0].missing.len(), 3, "{:?}", found[0].missing);
    let log = outcome.notes.join("\n");
    assert!(log.contains("found a Minimum install"), "{log}");
    assert!(!log.contains("nothing to offer"), "{log}");
    assert!(log.contains("finished complete: 0 offered"), "{log}");

    // One road texture gone: the engine cannot start, so it is not offered.
    game(&installed);
    let texture = content::engine_content()
        .into_iter()
        .map(|item| item.path)
        .find(|path| path.contains("roadtextures/"))
        .unwrap();
    fs::remove_file(installed.join(texture.replacen("Standard", "gamedata", 1))).unwrap();
    let (found, outcome) = run(&env, &limits());
    assert_eq!(
        only(&found),
        [(Source::IncompleteInstall, real(&installed))]
    );
    assert_eq!(found[0].missing, [texture]);
    let log = outcome.notes.join("\n");
    assert!(log.contains("lacks 1 game files"), "{log}");
    // Setup refuses it with the same list.
    let refused = crate::player_config::disc::detect(&found[0].path)
        .err()
        .unwrap();
    assert!(
        refused.message.contains("missing a game file"),
        "{}",
        refused.message
    );

    // A scene file gone as well changes nothing about it being incomplete.
    fs::remove_dir_all(installed.join("max")).unwrap();
    let (found, _) = run(&env, &limits());
    assert_eq!(found[0].source, Source::IncompleteInstall);
    assert_eq!(found[0].missing.len(), 4);

    // A disc image beside it is found, and ranks before either kind.
    image(&home.join("Downloads"), "any-name.iso", root);
    let (found, _) = run(&env, &limits());
    assert_eq!(
        only(&found),
        [
            (
                Source::DiscImage,
                real(&home.join("Downloads/any-name.iso"))
            ),
            (Source::IncompleteInstall, real(&installed)),
        ]
    );
    assert!(crate::player_config::disc::detect(&found[0].path).is_ok());

    // Not laid out like an installed game at all: nothing recorded.
    fs::remove_file(installed.join("mc.exe")).unwrap();
    let (found, _) = run(&env, &limits());
    assert_eq!(found.len(), 1);
}

#[test]
fn offer_order_prefers_installed_then_newer_versions_then_folders_over_images() {
    let make = |source, version, order| Candidate {
        path: format!("/{order}").into(),
        source,
        version,
        missing: Vec::new(),
        order,
    };
    let mut found = [
        make(Source::DiscImage, None, 0),
        make(Source::DiscFolder, None, 1),
        make(Source::Installed, Some("unrecognized"), 2),
        make(Source::Installed, Some("1.3"), 3),
        make(Source::Installed, Some("1.4"), 4),
        make(Source::Installed, Some("1.4"), 5),
    ];
    found.sort_by_key(Candidate::rank);
    let order: Vec<_> = found.iter().map(|c| c.order).collect();
    assert_eq!(order, [4, 5, 3, 2, 1, 0]);
}

#[cfg(unix)]
#[test]
fn images_are_filtered_by_size_before_any_disc_reading() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let env = linux(root);
    let downloads = env.home.clone().unwrap().join("Downloads");
    image(&downloads, "small.iso", root);
    // The shipped limits expect a real disc's size; the invented image is not.
    let (found, outcome) = run(&env, &Limits::default());
    assert!(found.is_empty());
    assert_eq!(outcome.images_opened, 0);
    let (found, outcome) = run(&env, &limits());
    assert_eq!(found.len(), 1);
    assert_eq!(outcome.images_opened, 1);
}

#[cfg(unix)]
#[test]
fn no_more_than_the_image_limit_is_opened() {
    let temp = tempfile::tempdir().unwrap();
    let env = linux(temp.path());
    let downloads = env.home.clone().unwrap().join("Downloads");
    fs::create_dir_all(&downloads).unwrap();
    for n in 0..80 {
        fs::write(downloads.join(format!("file{n}.iso")), vec![1u8; 3000]).unwrap();
    }
    let (found, outcome) = run(&env, &limits());
    assert!(found.is_empty());
    assert_eq!(outcome.images_opened, Limits::default().max_images);
}

// The bounds: depth, width, time, cancel, links and a stuck system call.

#[test]
fn deep_trees_are_not_walked_past_the_depth_limit() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut env = Environment::empty(Os::Windows, root);
    env.vars.insert("ProgramFiles".into(), root.join("pf"));
    let mut deep = root.join("pf");
    for _ in 0..40 {
        deep.push("level");
    }
    game(&deep.join(TITLE_FOLDER));
    game(&root.join("pf/Hasbro/Monopoly Tycoon"));
    let (found, outcome) = run(&env, &limits());
    assert_eq!(found.len(), 1, "only the game two levels down");
    assert!(outcome.complete);
    assert!(outcome.entries_read < 50, "{}", outcome.entries_read);
}

fn wide(folder: &Path, count: usize) {
    fs::create_dir_all(folder).unwrap();
    for n in 0..count {
        fs::create_dir(folder.join(format!("program-{n:05}"))).unwrap();
    }
}

#[test]
fn wide_folders_stop_at_the_entry_budget() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut env = Environment::empty(Os::Windows, root);
    env.vars.insert("ProgramFiles".into(), root.join("pf"));
    wide(&root.join("pf"), 1500);
    let (found, outcome) = run(
        &env,
        &Limits {
            max_entries: 400,
            ..limits()
        },
    );
    assert!(found.is_empty());
    assert!(!outcome.complete);
    assert!(outcome.entries_read <= 400, "{}", outcome.entries_read);
}

#[test]
fn one_enormous_folder_is_read_only_up_to_the_directory_limit() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut env = Environment::empty(Os::Windows, root);
    env.vars.insert("ProgramFiles".into(), root.join("pf"));
    wide(&root.join("pf"), MAX_DIRECTORY_ENTRIES + 300);
    let (_, outcome) = run(&env, &limits());
    // The folder itself, then each of its (empty) children once.
    assert_eq!(outcome.entries_read, MAX_DIRECTORY_ENTRIES);
    assert!(outcome.complete);
}

#[cfg(unix)]
#[test]
fn an_expired_time_budget_reads_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let env = linux(root);
    game(
        &env.home
            .clone()
            .unwrap()
            .join(".wine/drive_c/Program Files/Monopoly Tycoon"),
    );
    let (found, outcome) = run(
        &env,
        &Limits {
            budget: Duration::ZERO,
            ..limits()
        },
    );
    assert!(found.is_empty());
    assert!(!outcome.complete);
    assert_eq!(outcome.entries_read, 0);
}

#[test]
fn the_time_budget_also_stops_a_search_in_progress() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut env = Environment::empty(Os::Windows, root);
    env.vars.insert("ProgramFiles".into(), root.join("pf"));
    wide(&root.join("pf"), 3000);
    // Reading 3000 folders and listing each takes far longer than a millisecond.
    let (_, outcome) = run(
        &env,
        &Limits {
            budget: Duration::from_millis(1),
            ..limits()
        },
    );
    assert!(!outcome.complete);
    assert!(outcome.entries_read < 3000, "{}", outcome.entries_read);
}

#[cfg(unix)]
#[test]
fn cancelling_stops_the_search() {
    let temp = tempfile::tempdir().unwrap();
    let env = linux(temp.path());
    let cancel = AtomicBool::new(true);
    let (found, outcome) = search(&env, &limits(), &cancel);
    assert!(found.is_empty() && !outcome.complete && outcome.entries_read == 0);
}

#[cfg(unix)]
#[test]
fn symlinks_are_not_followed_so_loops_and_links_out_of_a_place_are_ignored() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let env = linux(root);
    let downloads = env.home.clone().unwrap().join("Downloads");
    fs::create_dir_all(&downloads).unwrap();
    // A game that is reachable only through links.
    game(&root.join("elsewhere/Monopoly Tycoon"));
    std::os::unix::fs::symlink(
        root.join("elsewhere/Monopoly Tycoon"),
        downloads.join(TITLE_FOLDER),
    )
    .unwrap();
    std::os::unix::fs::symlink(&downloads, downloads.join("loop")).unwrap();
    std::os::unix::fs::symlink("..", downloads.join("Monopoly up")).unwrap();
    let (found, outcome) = run(&env, &limits());
    assert!(found.is_empty());
    assert!(outcome.complete);
    assert!(outcome.entries_read < 20, "{}", outcome.entries_read);
}

#[cfg(unix)]
#[test]
fn the_filesystem_root_and_folders_above_home_are_never_searched() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let env = linux(root);
    game(&root.join(TITLE_FOLDER));
    // A place that resolves to a folder holding the home folder is skipped.
    let mut walk_env = env.clone();
    walk_env.home = Some(root.join("home/ann"));
    let sink = Mutex::new(Vec::new());
    let cancel = AtomicBool::new(false);
    let limits = limits();
    let mut walk = Walk {
        env: &walk_env,
        limits: &limits,
        deadline: Instant::now() + Duration::from_secs(60),
        cancel: &cancel,
        sink: &sink,
        entries: 0,
        images: 0,
        stopped: false,
        seen_dirs: HashSet::new(),
        seen_files: HashSet::new(),
        seen_prefixes: HashSet::new(),
        network: Vec::new(),
        canonicalize: system_canonicalize,
        skipped_links: 0,
        skipped_unreadable: 0,
        reported: HashSet::new(),
        notes: Vec::new(),
    };
    assert_eq!(walk.open_place(Path::new("/")), None);
    assert_eq!(walk.open_place(root), None);
    assert_eq!(walk.open_place(&root.join("home")), None);
    assert!(walk.open_place(&root.join("home/ann")).is_some());
}

#[test]
fn a_search_stuck_in_a_system_call_is_abandoned_after_budget_and_grace() {
    let started = Instant::now();
    let found = find_with(
        None,
        || {
            std::thread::sleep(Duration::from_millis(1500));
            Environment::empty(Os::Linux, "/nonexistent-search-root")
        },
        Limits {
            budget: Duration::from_millis(50),
            grace: Duration::from_millis(100),
            ..Limits::default()
        },
    );
    assert!(found.is_empty());
    assert!(started.elapsed() < Duration::from_millis(1000));
}

#[cfg(unix)]
#[test]
fn a_finished_search_is_returned_without_waiting_for_the_budget() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().to_owned();
    let env = linux(&root);
    let installed = env
        .home
        .clone()
        .unwrap()
        .join(".wine/drive_c/Program Files/Monopoly Tycoon");
    game(&installed);
    let started = Instant::now();
    let found = find_with(None, move || env, limits());
    assert_eq!(summary(&found), [(Source::Installed, real(&installed))]);
    assert!(started.elapsed() < Duration::from_secs(30));
}

/// Stands in for a drive whose root the system will not canonicalize
/// (Windows error 1, "Incorrect function", on some optical and virtual
/// drives).
fn refuses(_: &Path) -> io::Result<PathBuf> {
    Err(io::Error::from_raw_os_error(1))
}

#[test]
fn a_path_the_system_will_not_resolve_is_used_as_written_when_it_exists() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("disc");
    fs::create_dir_all(&folder).unwrap();
    let (resolved, refused) = resolve_with(&folder, refuses).unwrap();
    assert_eq!(resolved, std::path::absolute(&folder).unwrap());
    assert_eq!(refused.unwrap().raw_os_error(), Some(1));
    // Where the system can resolve it, nothing is said.
    let (real, refused) = resolve_with(&folder, system_canonicalize).unwrap();
    assert_eq!(real, fs::canonicalize(&folder).unwrap());
    assert!(refused.is_none());
}

#[test]
fn a_missing_link_or_dotted_path_is_not_resolved_by_the_fallback() {
    let temp = tempfile::tempdir().unwrap();
    let missing = resolve_with(&temp.path().join("none"), refuses).unwrap_err();
    assert_eq!(missing.kind(), io::ErrorKind::NotFound);
    assert!(missing.to_string().contains("os error 1"), "{missing}");
    let dotted = temp.path().join("a/../b");
    fs::create_dir_all(temp.path().join("a")).unwrap();
    fs::create_dir_all(temp.path().join("b")).unwrap();
    assert!(resolve_with(&dotted, refuses).is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(temp.path().join("b"), temp.path().join("link")).unwrap();
        let link = resolve_with(&temp.path().join("link"), refuses).unwrap_err();
        assert!(link.to_string().contains("link"), "{link}");
    }
}

#[test]
fn a_disc_whose_drive_refuses_canonicalizing_is_still_offered_and_the_log_says_so() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut env = Environment::empty(Os::Windows, root);
    env.home = Some(root.join("c/Users/ann"));
    fs::create_dir_all(env.home.as_ref().unwrap()).unwrap();
    env.drives = vec![
        Drive {
            root: root.join("c"),
            kind: DriveKind::Fixed,
        },
        Drive {
            root: root.join("d"),
            kind: DriveKind::Optical,
        },
    ];
    disc(&root.join("d"));
    image(&root.join("c/Users/ann/Downloads"), "mt.iso", root);
    let sink = Mutex::new(Vec::new());
    let outcome = search_with(&env, &limits(), &AtomicBool::new(false), &sink, refuses);
    let found = ranked(&sink);
    assert_eq!(
        summary(&found),
        [
            (
                Source::DiscFolder,
                std::path::absolute(root.join("d")).unwrap()
            ),
            (
                Source::DiscImage,
                std::path::absolute(root.join("c/Users/ann/Downloads/mt.iso")).unwrap()
            ),
        ]
    );
    let log = outcome.notes.join("\n");
    assert!(log.contains("drives:"), "{log}");
    assert!(log.contains("(Optical)"), "{log}");
    assert!(log.contains("could not be resolved"), "{log}");
    assert!(log.contains("offering"), "{log}");
}

#[test]
fn every_left_out_place_says_why() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut env = Environment::empty(Os::Windows, root);
    env.home = Some(root.join("c/Users/ann"));
    fs::create_dir_all(env.home.as_ref().unwrap()).unwrap();
    env.drives = vec![
        Drive {
            root: root.join("d"),
            kind: DriveKind::Optical,
        },
        Drive {
            root: root.join("e"),
            kind: DriveKind::Optical,
        },
    ];
    // An optical drive with a disc that is not this game, and a missing one.
    fs::create_dir_all(root.join("d/Other Disc")).unwrap();
    fs::write(root.join("d/readme.txt"), b"invented").unwrap();
    // A game folder that setup would refuse.
    let broken = root.join("c/Custom/Anything");
    game(&broken);
    fs::remove_file(broken.join("language/usa/tycoon.bin")).unwrap();
    env.registry = vec![broken, root.join("c/Gone"), root.join("c")];
    let (found, outcome) = run(&env, &limits());
    assert!(found.is_empty());
    let log = outcome.notes.join("\n");
    for expected in [
        "drives:",
        "installed game but setup would not accept it",
        "Gone: not present",
        "it holds the home folder",
        "no game or disc at the top of",
        "e: not present",
        "finished complete: 0 offered",
    ] {
        assert!(log.contains(expected), "missing {expected:?} in\n{log}");
    }
}

#[test]
fn the_log_is_bounded() {
    let temp = tempfile::tempdir().unwrap();
    let mut env = Environment::empty(Os::Windows, temp.path());
    env.registry = (0..MAX_NOTES * 2)
        .map(|n| temp.path().join(format!("missing-{n}")))
        .collect();
    let (_, outcome) = run(&env, &limits());
    assert_eq!(outcome.notes.len(), MAX_NOTES + 1);
    assert_eq!(outcome.notes.last().unwrap(), "further notes left out");
}

#[test]
fn the_top_of_the_file_system_is_too_broad_and_a_drive_root_is_not() {
    assert!(!is_drive_root(Path::new("/")));
    assert!(!is_drive_root(Path::new("/media/disc")));
    #[cfg(unix)]
    assert_eq!(
        too_broad(Path::new("/"), None),
        Some("it is the top of the file system")
    );
    assert_eq!(
        too_broad(Path::new("/home"), Some(Path::new("/home/ann"))),
        Some("it holds the home folder")
    );
    assert_eq!(
        too_broad(Path::new("/home/ann"), Some(Path::new("/home/ann"))),
        None
    );
}

#[cfg(windows)]
#[test]
fn windows_drive_roots_are_places_even_with_the_home_folder_on_them() {
    for root in [r"C:\", r"D:\", r"\\?\D:\", r"\\?\C:\"] {
        assert!(is_drive_root(Path::new(root)), "{root}");
        assert_eq!(
            too_broad(Path::new(root), Some(Path::new(r"C:\Users\ann"))),
            None,
            "{root}"
        );
    }
    for folder in [
        r"C:\Users",
        r"\\?\C:\Users\ann",
        r"\\server\share\",
        r"\\?\UNC\server\share\",
    ] {
        assert!(!is_drive_root(Path::new(folder)), "{folder}");
    }
    assert_eq!(
        too_broad(Path::new(r"C:\Users"), Some(Path::new(r"C:\Users\ann"))),
        Some("it holds the home folder")
    );
    // The system drive of the machine running the test: it holds the home
    // folder, and is still opened.
    let system = std::env::var_os("SystemDrive").map_or_else(|| r"C:".into(), PathBuf::from);
    let system = PathBuf::from(format!(r"{}\", system.display()));
    let mut env = Environment::empty(Os::Windows, "");
    env.home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let sink = Mutex::new(Vec::new());
    let cancel = AtomicBool::new(false);
    let limits = limits();
    let mut walk = Walk {
        env: &env,
        limits: &limits,
        deadline: Instant::now() + Duration::from_secs(60),
        cancel: &cancel,
        sink: &sink,
        entries: 0,
        images: 0,
        stopped: false,
        seen_dirs: HashSet::new(),
        seen_files: HashSet::new(),
        seen_prefixes: HashSet::new(),
        network: Vec::new(),
        canonicalize: system_canonicalize,
        skipped_links: 0,
        skipped_unreadable: 0,
        reported: HashSet::new(),
        notes: Vec::new(),
    };
    assert!(walk.open_place(&system).is_some(), "{:?}", walk.notes);
}

#[cfg(windows)]
#[test]
fn canonicalizing_a_drive_root_gives_a_verbatim_path_that_is_a_drive_root() {
    let system = std::env::var_os("SystemDrive").map_or_else(|| r"C:".into(), PathBuf::from);
    let root = PathBuf::from(format!(r"{}\", system.display()));
    let (real, refused) = resolve_with(&root, system_canonicalize).unwrap();
    assert!(refused.is_none());
    assert!(is_drive_root(&real), "{}", real.display());
    assert_eq!(plain(real), root);
}

/// Runs the search against the machine it runs on and prints what it did.
/// For checking a real drive by hand (`cargo test ... -- --ignored
/// --nocapture real_machine`); it asserts nothing about what is installed.
#[ignore]
#[test]
fn real_machine_search_prints_what_it_found() {
    let env = Environment::current();
    let (found, outcome) = run(&env, &Limits::default());
    for line in &outcome.notes {
        println!("note: {line}");
    }
    for candidate in &found {
        println!(
            "candidate: {:?} {}",
            candidate.source,
            candidate.path.display()
        );
    }
}

#[cfg(windows)]
#[test]
fn windows_paths_without_an_identity_compare_by_one_spelling() {
    let spellings = [
        r"\\?\D:\Monopoly Tycoon",
        r"D:\Monopoly Tycoon",
        r"d:\monopoly tycoon",
    ];
    let keys: HashSet<_> = spellings
        .iter()
        .map(|spelling| lexical_key(Path::new(spelling)))
        .collect();
    assert_eq!(keys.len(), 1, "{keys:?}");
}

// A real Mac's mount table and mounted discs; compiled on every Unix host so
// it is type-checked everywhere, run only on macOS.
#[cfg(unix)]
mod macos;

/// Two folders that differ only in case are different folders on a volume
/// that tells them apart, and the search must keep them apart. Skipped where
/// the volume cannot hold both.
#[test]
fn folders_differing_only_in_case_stay_two_places_on_a_case_sensitive_volume() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let programs = root.join("pf");
    let names = [TITLE_FOLDER.to_owned(), TITLE_FOLDER.to_ascii_lowercase()];
    for name in &names {
        fs::create_dir_all(programs.join(name)).unwrap();
    }
    if fs::read_dir(&programs).unwrap().count() < 2 {
        return;
    }
    assert_ne!(
        place_key(&programs.join(&names[0])),
        place_key(&programs.join(&names[1]))
    );
    for name in &names {
        game(&programs.join(name));
    }
    let mut env = Environment::empty(Os::Windows, root);
    env.vars.insert("ProgramFiles".into(), programs);
    let (found, _) = run(&env, &limits());
    assert_eq!(found.len(), 2, "{found:?}");
}

/// A disc is one candidate whatever the case of its title folder, whether the
/// system resolves the folders or refuses to. Volumes on Windows and macOS
/// ignore case, so the folder asked for and the folder listed are one.
#[test]
fn a_disc_is_offered_once_whatever_the_case_of_its_title_folder() {
    for canonicalize in [system_canonicalize, refuses] {
        for title in ["monopoly tycoon", "MONOPOLY TYCOON", "Monopoly TYCOON"] {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path();
            let mut env = Environment::empty(Os::Windows, root);
            env.drives = vec![Drive {
                root: root.join("d"),
                kind: DriveKind::Optical,
            }];
            disc(&root.join("d"));
            if title != "monopoly tycoon" {
                // Through a second name: on a volume that ignores case a
                // direct rename to another spelling may do nothing.
                fs::rename(root.join("d/monopoly tycoon"), root.join("d/tmp-name")).unwrap();
                fs::rename(root.join("d/tmp-name"), root.join("d").join(title)).unwrap();
            }
            let sink = Mutex::new(Vec::new());
            let outcome = search_with(
                &env,
                &limits(),
                &AtomicBool::new(false),
                &sink,
                canonicalize,
            );
            let found = ranked(&sink);
            assert_eq!(
                found.len(),
                1,
                "{title}: {found:?}\n{}",
                outcome.notes.join("\n")
            );
            assert_eq!(found[0].source, Source::DiscFolder);
        }
    }
}

#[test]
fn windows_steam_folders_are_built_one_component_at_a_time() {
    let program_files = Path::new("C:\\Program Files");
    let mut windows = Environment::empty(Os::Windows, "");
    windows
        .vars
        .insert("ProgramFiles".into(), program_files.to_owned());
    let expected = Place::Programs {
        path: program_files.join("Steam").join("steamapps").join("common"),
        depth: 1,
    };
    assert!(places(&windows).contains(&expected));
}

#[test]
fn log_paths_use_the_platform_separator_throughout() {
    let mixed = Path::new("base").join("Steam/steamapps/common");
    let one_style = Path::new("base")
        .join("Steam")
        .join("steamapps")
        .join("common");
    assert_eq!(shown(&mixed), one_style.display().to_string());
    #[cfg(windows)]
    assert_eq!(
        shown(Path::new(r"\\?\C:\Program Files\Steam/steamapps")),
        r"C:\Program Files\Steam\steamapps"
    );
}

#[test]
fn a_place_reached_from_several_roots_is_noted_once() {
    let temp = tempfile::tempdir().unwrap();
    let missing = temp.path().join("Games").join("Gone");
    let mut env = Environment::empty(Os::Windows, "");
    env.registry = vec![missing.clone(), missing.clone()];
    let (found, outcome) = run(&env, &limits());
    assert!(found.is_empty());
    let line = format!("left out {}: not present", shown(&missing));
    let count = outcome.notes.iter().filter(|note| **note == line).count();
    assert_eq!(count, 1, "{:#?}", outcome.notes);
}

#[test]
fn the_closing_line_counts_links_and_unreadable_entries_apart() {
    let temp = tempfile::tempdir().unwrap();
    let mut env = Environment::empty(Os::Windows, "");
    env.registry = vec![temp.path().to_owned()];
    let (_, outcome) = run(&env, &limits());
    let closing = outcome.notes.last().unwrap();
    assert!(
        closing.contains("left out as links, 0 unreadable"),
        "{closing}"
    );
}
