//! Every layout here is built from invented files under a scratch folder. The
//! Windows and macOS lists are exercised on whatever host runs the tests; they
//! have never run against a real Windows or macOS machine.
use super::{
    environment::{
        Drive, DriveKind, Mount, Os, is_network, parse_macos_mount, parse_proc_mounts,
        parse_user_dirs, places, wine_install_path, wine_path_in_prefix,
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
    fs::remove_file(broken.join("max/archive.bin")).unwrap();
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
    let prefix = Path::new("/p");
    assert_eq!(
        wine_path_in_prefix(prefix, "c:\\Games\\MT"),
        Some(prefix.join("drive_c").join("Games").join("MT"))
    );
    assert_eq!(wine_path_in_prefix(prefix, "D:\\Games"), None);
    assert_eq!(wine_path_in_prefix(prefix, "C:\\..\\..\\etc"), None);
}

#[test]
fn offer_order_prefers_installed_then_newer_versions_then_folders_over_images() {
    let make = |source, version, order| Candidate {
        path: format!("/{order}").into(),
        source,
        version,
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
