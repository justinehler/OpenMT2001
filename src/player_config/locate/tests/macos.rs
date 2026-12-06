//! The macOS side of the search against a real Mac: a real mount table, a
//! real `/Volumes` and discs mounted with `hdiutil`. The other tests build the
//! macOS layout in a scratch folder; this one is for a machine that is a Mac.
//!
//! It builds the invented game disc the other tests use, wraps it in disk
//! images (an HFS+ image, a disc image and a CD master), mounts each read-only
//! and hidden from the Finder, then runs the production search with the real
//! `Environment::current()` (only the home folder is pointed at a scratch
//! folder holding an invented installed copy) and checks what is offered.
//!
//! Without `hdiutil`, or when an image cannot be made or mounted, the test
//! says so on stderr and passes, except on GitHub Actions or with
//! `OPENMT_REQUIRE_MACOS_MOUNT=1`, where a skipped proof is a failure. Every
//! mounted image is detached by a drop guard, also when an assertion fails.
//!
//! Everything it prints goes straight to stderr, which the test harness does
//! not capture, so the log of a passing run shows the mount table, `/Volumes`
//! and the places the search read.
// Only the test below needs most of this, and it runs on a Mac.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]
use super::*;
use std::{
    io::{self, Write as _},
    process::{Command, Stdio},
    thread,
};

const HDIUTIL: &str = "/usr/bin/hdiutil";
const MOUNT: &str = "/sbin/mount";

fn say(text: impl AsRef<str>) {
    let _ = writeln!(io::stderr().lock(), "macos-search: {}", text.as_ref());
}

/// What a finished tool printed.
struct Ran {
    success: bool,
    stdout: String,
    stderr: String,
}
impl Ran {
    fn describe(&self) -> String {
        format!(
            "{}; stdout: {:?}; stderr: {:?}",
            if self.success { "ok" } else { "failed" },
            self.stdout.trim(),
            self.stderr.trim()
        )
    }
}

/// Runs a tool with its output in files (a helper process that outlives it
/// cannot hold a pipe open) and kills it when it takes longer than `limit`.
fn run_tool(scratch: &Path, program: &str, args: &[&str], limit: Duration) -> Ran {
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let out_path = scratch.join(format!("tool-{n}.out"));
    let err_path = scratch.join(format!("tool-{n}.err"));
    let spawned = (|| {
        Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(fs::File::create(&out_path)?)
            .stderr(fs::File::create(&err_path)?)
            .spawn()
    })();
    let mut success = false;
    let mut note = String::new();
    match spawned {
        Err(error) => note = format!("could not start {program}: {error}"),
        Ok(mut child) => {
            let started = Instant::now();
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        success = status.success();
                        break;
                    }
                    Ok(None) if started.elapsed() < limit => {
                        thread::sleep(Duration::from_millis(50));
                    }
                    Ok(None) => {
                        // Our own child, started above.
                        let _ = child.kill();
                        let _ = child.wait();
                        note = format!("timed out after {limit:?}");
                        break;
                    }
                    Err(error) => {
                        note = format!("cannot wait for {program}: {error}");
                        break;
                    }
                }
            }
        }
    }
    let text = |path: &Path| fs::read_to_string(path).unwrap_or_default();
    Ran {
        success,
        stdout: text(&out_path),
        stderr: format!("{}{note}", text(&err_path)),
    }
}

/// `hdiutil ARGS`, tried up to `tries` times; the last answer, and the lines
/// said about each failed try.
fn hdiutil(scratch: &Path, args: &[&str], limit: Duration, tries: u32) -> Ran {
    let mut ran = run_tool(scratch, HDIUTIL, args, limit);
    for attempt in 1..tries {
        if ran.success {
            break;
        }
        say(format!(
            "hdiutil {} try {attempt} {}",
            args[0],
            ran.describe()
        ));
        thread::sleep(Duration::from_secs(3));
        ran = run_tool(scratch, HDIUTIL, args, limit);
    }
    ran
}

/// The text of every `<string>` that follows `<key>KEY</key>` in an XML
/// property list, in order.
fn plist_strings(plist: &str, key: &str) -> Vec<String> {
    let marker = format!("<key>{key}</key>");
    plist
        .split(&marker)
        .skip(1)
        .filter_map(|rest| {
            let value = rest.trim_start().strip_prefix("<string>")?;
            let value = &value[..value.find("</string>")?];
            Some(
                value
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&quot;", "\"")
                    .replace("&apos;", "'")
                    .replace("&amp;", "&"),
            )
        })
        .collect()
}

/// A mounted disk image. Dropping it detaches it, forcibly, with retries.
struct Mounted {
    point: PathBuf,
    /// The whole device (`/dev/disk4`), which detaches every volume on it.
    device: Option<String>,
    scratch: PathBuf,
}
impl Mounted {
    /// `hdiutil attach` of `image`, read-only and hidden from the Finder.
    fn attach(scratch: &Path, image: &Path) -> Result<Self, String> {
        let image = image.to_str().ok_or("image path is not UTF-8")?;
        let ran = hdiutil(
            scratch,
            &[
                "attach",
                "-nobrowse",
                "-readonly",
                "-noverify",
                "-noautoopen",
                "-plist",
                image,
            ],
            Duration::from_secs(90),
            3,
        );
        let device = plist_strings(&ran.stdout, "dev-entry").into_iter().next();
        let point = plist_strings(&ran.stdout, "mount-point").into_iter().next();
        // From here on the guard owns the mount, however the rest goes.
        let mounted = point.map(|point| Self {
            point: PathBuf::from(point),
            device: device.clone(),
            scratch: scratch.to_owned(),
        });
        if !ran.success {
            return Err(format!("attach {image}: {}", ran.describe()));
        }
        let mounted = mounted
            .ok_or_else(|| format!("attach {image} printed no mount point: {}", ran.describe()))?;
        // The volume is listed as soon as attach returns; give a slow runner a moment.
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(15) {
            if fs::read_dir(&mounted.point).is_ok_and(|mut dir| dir.next().is_some()) {
                return Ok(mounted);
            }
            thread::sleep(Duration::from_millis(200));
        }
        Err(format!(
            "{} stayed empty after attach",
            mounted.point.display()
        ))
    }
}
impl Drop for Mounted {
    fn drop(&mut self) {
        let target = self
            .device
            .clone()
            .unwrap_or_else(|| self.point.display().to_string());
        for attempt in 1..=4 {
            let ran = run_tool(
                &self.scratch,
                HDIUTIL,
                &["detach", "-force", &target],
                Duration::from_secs(60),
            );
            if ran.success {
                say(format!("detached {target}"));
                return;
            }
            say(format!("detach {target} try {attempt}: {}", ran.describe()));
            thread::sleep(Duration::from_secs(2));
        }
        say(format!(
            "COULD NOT DETACH {target}; the volume stays until the runner is recycled"
        ));
    }
}

/// Why a scenario did not complete: it could not be set up on this machine
/// (skipped, unless the proof is required here), or the search was wrong.
enum Problem {
    Skip(String),
    Fail(String),
}
fn ensure(ok: bool, what: impl FnOnce() -> String) -> Result<(), Problem> {
    if ok {
        Ok(())
    } else {
        Err(Problem::Fail(what()))
    }
}

/// How each disk image of the invented disc is made, and what the system is
/// expected to mount it as.
struct Kind {
    label: &'static str,
    /// The file systems the mount table may name for the mounted volume;
    /// empty accepts any local one.
    file_systems: &'static [&'static str],
}
const KINDS: [Kind; 3] = [
    // The disc copied onto a hard-disk-style volume.
    Kind {
        label: "hfs-dmg",
        file_systems: &["hfs", "apfs"],
    },
    // An ISO 9660 disc image: what a DVD drive's volume looks like.
    Kind {
        label: "iso-image",
        file_systems: &["cd9660", "udf"],
    },
    // The same as a CD master (.cdr), the image kind Disk Utility writes.
    Kind {
        label: "cd-master",
        file_systems: &["cd9660", "udf"],
    },
];

/// Makes the image of `kind` from the invented disc in `source`.
fn make_image(
    scratch: &Path,
    source: &Path,
    volume: &str,
    kind: &Kind,
) -> Result<PathBuf, Problem> {
    let limit = Duration::from_secs(120);
    let source = source
        .to_str()
        .ok_or_else(|| Problem::Skip("source path is not UTF-8".into()))?;
    let step = |args: &[&str]| -> Result<(), Problem> {
        let ran = hdiutil(scratch, args, limit, 2);
        if ran.success {
            Ok(())
        } else {
            Err(Problem::Skip(format!(
                "hdiutil {}: {}",
                args[0],
                ran.describe()
            )))
        }
    };
    let dir = scratch.join(kind.label);
    fs::create_dir_all(&dir).unwrap();
    let name = |path: &Path| path.display().to_string();
    match kind.label {
        "hfs-dmg" => {
            let image = dir.join("disc.dmg");
            step(&[
                "create",
                "-ov",
                "-srcfolder",
                source,
                "-fs",
                "HFS+",
                "-volname",
                volume,
                "-format",
                "UDZO",
                &name(&image),
            ])?;
            Ok(image)
        }
        _ => {
            let image = dir.join("disc.iso");
            step(&[
                "makehybrid",
                "-iso",
                "-joliet",
                "-default-volume-name",
                volume,
                "-o",
                &name(&image),
                source,
            ])?;
            if kind.label == "iso-image" {
                return Ok(image);
            }
            step(&[
                "convert",
                &name(&image),
                "-format",
                "UDTO",
                "-o",
                &name(&dir.join("disc")),
            ])?;
            Ok(dir.join("disc.cdr"))
        }
    }
}

/// What the machine says about itself, for the log.
fn log_machine(scratch: &Path) {
    say(format!(
        "mount table: {}",
        run_tool(scratch, MOUNT, &[], Duration::from_secs(20)).describe()
    ));
    let listing = fs::read_dir("/Volumes").map_or_else(
        |error| format!("cannot read /Volumes: {error}"),
        |entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| {
                    let kind = entry.file_type().map_or("?", |kind| {
                        if kind.is_symlink() {
                            "link"
                        } else if kind.is_dir() {
                            "folder"
                        } else {
                            "file"
                        }
                    });
                    format!("{} ({kind})", entry.file_name().to_string_lossy())
                })
                .collect::<Vec<_>>()
                .join(", ")
        },
    );
    say(format!("/Volumes holds: {listing}"));
}

/// The real machine's environment with the home folder pointed at `home`.
fn real_environment(home: &Path) -> Environment {
    let mut env = Environment::current();
    env.home = Some(home.to_owned());
    env
}

fn search_summary(
    label: &str,
    env: &Environment,
    limits: &Limits,
) -> Result<Vec<(Source, PathBuf)>, Problem> {
    let started = Instant::now();
    let (found, outcome) = run(env, limits);
    say(format!(
        "{label}: {} offered in {:?}; complete: {}; {} entries read; {} images opened",
        found.len(),
        started.elapsed(),
        outcome.complete,
        outcome.entries_read,
        outcome.images_opened
    ));
    for line in &outcome.notes {
        say(format!("{label}: setup search: {line}"));
    }
    ensure(outcome.complete, || {
        format!("{label}: the search stopped early")
    })?;
    Ok(summary(&found))
}

/// One image: mount it, search the real machine, check what is offered, and
/// check it is not offered once detached.
fn scenario(
    scratch: &Path,
    source: &Path,
    home: &Path,
    installed: &Path,
    kind: &Kind,
) -> Result<(), Problem> {
    let label = kind.label;
    let volume = format!("MTSYNTH{}", std::process::id());
    let image = make_image(scratch, source, &volume, kind)?;
    let mounted = Mounted::attach(scratch, &image).map_err(Problem::Skip)?;
    say(format!("{label}: mounted at {}", mounted.point.display()));
    log_machine(scratch);
    let point = real(&mounted.point);
    let installed = real(installed);
    let limits = Limits {
        budget: Duration::from_secs(60),
        ..Limits::default()
    };

    // The real mount table lists the volume, with a local file system.
    let env = real_environment(home);
    let fs_name = env
        .mounts
        .iter()
        .find(|mount| mount.point == mounted.point || mount.point == point)
        .map(|mount| mount.fs.clone());
    say(format!(
        "{label}: the mount table says {fs_name:?} for {}",
        point.display()
    ));
    ensure(
        fs_name
            .as_deref()
            .is_some_and(|name| !name.is_empty() && !is_network(name)),
        || {
            format!(
                "{label}: {} is not in the parsed mount table: {:?}",
                point.display(),
                env.mounts
            )
        },
    )?;
    ensure(
        kind.file_systems
            .contains(&fs_name.as_deref().unwrap_or_default()),
        || {
            format!(
                "{label}: the system mounted it as {fs_name:?}, expected one of {:?}",
                kind.file_systems
            )
        },
    )?;

    let found = search_summary(label, &env, &limits)?;
    let expected = vec![
        (Source::Installed, installed.clone()),
        (Source::DiscFolder, point.clone()),
    ];
    ensure(found == expected, || {
        format!("{label}: offered {found:?}, expected {expected:?}")
    })?;

    // The whole production path: its own thread, the default limits.
    let started = Instant::now();
    let offered = find_with(
        None,
        {
            let home = home.to_owned();
            move || real_environment(&home)
        },
        Limits::default(),
    );
    let took = started.elapsed();
    say(format!(
        "{label}: find_with returned {} in {took:?}",
        offered.len()
    ));
    ensure(summary(&offered) == expected, || {
        format!("{label}: find_with offered {:?}", summary(&offered))
    })?;
    let defaults = Limits::default();
    ensure(
        took < defaults.budget + defaults.grace + Duration::from_secs(3),
        || format!("{label}: took {took:?}"),
    )?;
    for candidate in &offered {
        let accepted = crate::player_config::disc::detect(&candidate.path);
        ensure(accepted.is_ok(), || {
            format!(
                "{label}: the chooser would not accept {}: {:?}",
                candidate.path.display(),
                accepted.err()
            )
        })?;
    }

    drop(mounted);
    // Once it is gone the volume is not offered any more. A volume that is
    // slow to leave /Volumes is logged, not failed.
    let started = Instant::now();
    while point.exists() && started.elapsed() < Duration::from_secs(15) {
        thread::sleep(Duration::from_millis(200));
    }
    if point.exists() {
        say(format!(
            "{label}: {} is still there after detach",
            point.display()
        ));
    } else {
        let after = search_summary(
            &format!("{label} after detach"),
            &real_environment(home),
            &limits,
        )?;
        ensure(after == [(Source::Installed, installed)], || {
            format!("{label}: after detach offered {after:?}")
        })?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
fn mounted_discs_and_an_installed_copy_are_found_on_a_real_mac() {
    let required = std::env::var_os("GITHUB_ACTIONS").is_some_and(|value| value == "true")
        || std::env::var_os("OPENMT_REQUIRE_MACOS_MOUNT").is_some_and(|value| value == "1");
    if !Path::new(HDIUTIL).is_file() {
        assert!(
            !required,
            "the macOS mounted-disc check could not run: hdiutil is not installed"
        );
        say("SKIPPED: hdiutil is not installed");
        return;
    }
    // Other tests that search the real machine wait while discs are mounted.
    let _alone = REAL_MACHINE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let temp = tempfile::tempdir().unwrap();
    let scratch = temp.path();
    let home = scratch.join("home/ann");
    let installed = home.join("Applications/Monopoly Tycoon");
    game(&installed);
    let source = scratch.join("source-disc");
    disc(&source);
    log_machine(scratch);

    // Nothing is mounted yet: only the installed copy is offered, nothing
    // else on the machine (the system volumes, other apps).
    let limits = Limits {
        budget: Duration::from_secs(60),
        ..Limits::default()
    };
    let before = search_summary("before mounting", &real_environment(&home), &limits);
    let mut failures = Vec::new();
    match before {
        Ok(found) if found == [(Source::Installed, real(&installed))] => {}
        Ok(found) => failures.push(format!("before mounting: offered {found:?}")),
        Err(Problem::Fail(text) | Problem::Skip(text)) => failures.push(text),
    }
    let mut skips = Vec::new();
    let mut passed = 0;
    // Every image is tried, so one run shows all of what a Mac does.
    for kind in &KINDS {
        match scenario(scratch, &source, &home, &installed, kind) {
            Ok(()) => passed += 1,
            Err(Problem::Skip(text)) => skips.push(format!("{}: {text}", kind.label)),
            Err(Problem::Fail(text)) => failures.push(text),
        }
    }
    say(format!(
        "{passed} of {} images passed; skipped: {skips:?}; failed: {failures:?}",
        KINDS.len()
    ));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(
        skips.is_empty() || !required,
        "the macOS mounted-disc check could not run everything: {}",
        skips.join("\n")
    );
    if !skips.is_empty() {
        say(format!("SKIPPED: {}", skips.join("; ")));
    }
}

#[test]
fn attach_output_is_read_for_the_device_and_the_mount_point() {
    let plist = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\">\n<dict>\n\t<key>system-entities</key>\n\t<array>\n\t\t<dict>\n\t\t\t<key>content-hint</key>\n\t\t\t<string>GUID_partition_scheme</string>\n\t\t\t<key>dev-entry</key>\n\t\t\t<string>/dev/disk4</string>\n\t\t\t<key>potentially-mountable</key>\n\t\t\t<false/>\n\t\t</dict>\n\t\t<dict>\n\t\t\t<key>dev-entry</key>\n\t\t\t<string>/dev/disk4s1</string>\n\t\t\t<key>mount-point</key>\n\t\t\t<string>/Volumes/MT &amp; Co</string>\n\t\t</dict>\n\t</array>\n</dict>\n</plist>\n";
    assert_eq!(
        plist_strings(plist, "dev-entry"),
        ["/dev/disk4", "/dev/disk4s1"]
    );
    assert_eq!(plist_strings(plist, "mount-point"), ["/Volumes/MT & Co"]);
    assert!(plist_strings("nothing here", "mount-point").is_empty());
}
