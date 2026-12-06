//! What the search needs to know about the machine, as plain data, and the
//! per-OS lists of places an existing copy of the game can be. Everything in
//! here except `Environment::current` is a pure function, so the Windows and
//! macOS lists are exercised by tests on any host.
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Windows,
    Mac,
    Linux,
}

// Built by the Windows drive query and by tests.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveKind {
    Fixed,
    Removable,
    /// A CD or DVD drive; the search looks for a game disc in it.
    Optical,
}

/// A Windows drive letter. Network drives are never listed.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    pub root: PathBuf,
    pub kind: DriveKind,
}

/// One line of the system's mount table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    pub point: PathBuf,
    pub fs: String,
}

#[derive(Clone, Debug)]
pub struct Environment {
    pub os: Os,
    /// `/` on Unix. Tests point it at a scratch folder.
    pub root: PathBuf,
    pub home: Option<PathBuf>,
    pub user: Option<String>,
    /// The few environment variables the lists use (`ProgramFiles`,
    /// `ProgramFiles(x86)`, `OneDrive`, `WINEPREFIX`).
    pub vars: BTreeMap<String, PathBuf>,
    pub drives: Vec<Drive>,
    pub mounts: Vec<Mount>,
    /// Downloads, Desktop and Documents when the system says where they are;
    /// otherwise the usual names under the home folder.
    pub user_dirs: Vec<PathBuf>,
    /// Install folders the original installer recorded in the Windows registry.
    pub registry: Vec<PathBuf>,
}

impl Environment {
    pub fn empty(os: Os, root: impl Into<PathBuf>) -> Self {
        Self {
            os,
            root: root.into(),
            home: None,
            user: None,
            vars: BTreeMap::new(),
            drives: Vec::new(),
            mounts: Vec::new(),
            user_dirs: Vec::new(),
            registry: Vec::new(),
        }
    }

    /// Reads the real machine. Run it on the search thread: the mount table
    /// and the drive list can be slow on a machine with a stalled share.
    pub fn current() -> Self {
        let os = if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Mac
        } else {
            Os::Linux
        };
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        let mut env = Self::empty(os, if cfg!(windows) { "" } else { "/" });
        env.home = var(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(PathBuf::from)
            .filter(|path| path.is_absolute());
        env.user = var("USER")
            .or_else(|| var("USERNAME"))
            .and_then(|name| name.into_string().ok());
        for name in [
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramW6432",
            "OneDrive",
            "WINEPREFIX",
        ] {
            if let Some(value) = var(name).map(PathBuf::from).filter(|p| p.is_absolute()) {
                env.vars.insert(name.into(), value);
            }
        }
        match os {
            Os::Linux => {
                if let Ok(text) = read_small("/proc/self/mounts") {
                    env.mounts = parse_proc_mounts(&text);
                }
                if let Some(home) = &env.home {
                    let config = var("XDG_CONFIG_HOME")
                        .map(PathBuf::from)
                        .filter(|p| p.is_absolute())
                        .unwrap_or_else(|| home.join(".config"));
                    if let Ok(text) = read_small(config.join("user-dirs.dirs")) {
                        env.user_dirs = parse_user_dirs(&text, home);
                    }
                }
            }
            Os::Mac => {
                // Read-only listing of the mounted volumes with their file
                // systems, so network volumes and discs can be told apart.
                if let Ok(output) = std::process::Command::new("/sbin/mount")
                    .stdin(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .output()
                {
                    env.mounts = parse_macos_mount(&String::from_utf8_lossy(&output.stdout));
                }
            }
            Os::Windows => {
                #[cfg(windows)]
                {
                    env.drives = super::windows::drives();
                    env.registry = super::windows::install_directories();
                }
            }
        }
        env
    }
}

fn read_small(path: impl AsRef<Path>) -> std::io::Result<String> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(path)?
        .take(4 * 1024 * 1024)
        .read_to_string(&mut text)?;
    Ok(text)
}

/// Where to look, and how deep. Every place is read-only and bounded by the
/// search's time and entry limits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// Folders named like the game, up to `depth` levels below `path`
    /// (`Program Files/<publisher>/<title>` is two levels).
    Programs { path: PathBuf, depth: u8 },
    /// A folder that may itself be a game folder or disc, nothing deeper.
    Exact(PathBuf),
    /// A folder a person drops files in: disc images directly inside it, and
    /// game-named folders up to `depth` levels down.
    Loose { path: PathBuf, depth: u8 },
    /// A mounted disc or drive: the root itself, images in it, and game-named
    /// folders up to two levels down.
    Volume(PathBuf),
    /// A folder whose children are mounted volumes (`/media/<user>`).
    Volumes(PathBuf),
    /// A Wine prefix: the program folders of each drive it maps and the path
    /// the original installer wrote to the prefix's registry.
    Prefix(PathBuf),
    /// A folder whose children can be Wine prefixes (`~/Games`, bottles) and
    /// game-named folders one level down.
    Prefixes(PathBuf),
}

/// Program folders inside a Windows or Wine drive.
const PROGRAM_FOLDERS: [&str; 4] = ["Program Files", "Program Files (x86)", "Games", "GOG Games"];

/// The places to search, most likely first. Pure: it names folders and does
/// not look at the disk.
pub fn places(env: &Environment) -> Vec<Place> {
    let mut places = Vec::new();
    match env.os {
        Os::Windows => windows_places(env, &mut places),
        Os::Mac => macos_places(env, &mut places),
        Os::Linux => linux_places(env, &mut places),
    }
    user_places(env, &mut places);
    places
}

/// `base` with a `/`-separated `below` added one component at a time, so the
/// path keeps the platform's separator throughout (a string join would leave
/// `C:\Program Files\Steam/steamapps` on Windows).
fn joined(base: &Path, below: &str) -> PathBuf {
    below
        .split('/')
        .fold(base.to_owned(), |path, part| path.join(part))
}

fn windows_places(env: &Environment, places: &mut Vec<Place>) {
    places.extend(env.registry.iter().cloned().map(Place::Exact));
    for name in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        if let Some(path) = env.vars.get(name) {
            places.push(Place::Programs {
                path: path.clone(),
                depth: 2,
            });
            places.push(Place::Programs {
                path: joined(path, "Steam/steamapps/common"),
                depth: 1,
            });
        }
    }
    for drive in env
        .drives
        .iter()
        .filter(|drive| drive.kind != DriveKind::Optical)
    {
        // The `Program Files` of drives other than C: and the usual game
        // folders; the drive root itself is searched one level down.
        for name in PROGRAM_FOLDERS {
            places.push(Place::Programs {
                path: drive.root.join(name),
                depth: 2,
            });
        }
        places.push(if drive.kind == DriveKind::Removable {
            Place::Volume(drive.root.clone())
        } else {
            Place::Programs {
                path: drive.root.clone(),
                depth: 1,
            }
        });
    }
    places.extend(
        env.drives
            .iter()
            .filter(|drive| drive.kind == DriveKind::Optical)
            .map(|drive| Place::Volume(drive.root.clone())),
    );
}

fn macos_places(env: &Environment, places: &mut Vec<Place>) {
    places.push(Place::Programs {
        path: env.root.join("Applications"),
        depth: 2,
    });
    if let Some(home) = &env.home {
        places.push(Place::Programs {
            path: home.join("Applications"),
            depth: 2,
        });
        // Wine front ends keep one Windows C: drive per bottle.
        places.push(Place::Prefix(home.join(".wine")));
        for bottles in [
            "Library/Application Support/CrossOver/Bottles",
            "Library/Containers/com.isaacmarovitz.Whisky/Bottles",
        ] {
            places.push(Place::Prefixes(home.join(bottles)));
        }
        places.push(Place::Prefixes(home.join("Games")));
        places.push(Place::Programs {
            path: joined(home, "Library/Application Support/Steam/steamapps/common"),
            depth: 1,
        });
    }
    places.push(Place::Volumes(env.root.join("Volumes")));
    places.extend(optical_mounts(env));
}

fn linux_places(env: &Environment, places: &mut Vec<Place>) {
    if let Some(prefix) = env.vars.get("WINEPREFIX") {
        places.push(Place::Prefix(prefix.clone()));
    }
    if let Some(home) = &env.home {
        places.push(Place::Prefix(home.join(".wine")));
        for parent in [
            ".local/share/wineprefixes",
            ".PlayOnLinux/wineprefix",
            ".local/share/bottles/bottles",
            ".var/app/com.usebottles.bottles/data/bottles/bottles",
            "Games",
        ] {
            places.push(Place::Prefixes(joined(home, parent)));
        }
        for common in [
            ".steam/steam/steamapps/common",
            ".local/share/Steam/steamapps/common",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/common",
        ] {
            places.push(Place::Programs {
                path: joined(home, common),
                depth: 1,
            });
        }
    }
    if let Some(user) = &env.user {
        places.push(Place::Volumes(env.root.join("run/media").join(user)));
        places.push(Place::Volumes(env.root.join("media").join(user)));
    }
    places.push(Place::Volumes(env.root.join("media")));
    places.push(Place::Volumes(env.root.join("mnt")));
    places.extend(optical_mounts(env));
}

/// Discs the system has mounted wherever it mounted them.
fn optical_mounts(env: &Environment) -> impl Iterator<Item = Place> + '_ {
    env.mounts
        .iter()
        .filter(|mount| matches!(mount.fs.as_str(), "iso9660" | "udf" | "cd9660"))
        .map(|mount| Place::Volume(mount.point.clone()))
}

fn user_places(env: &Environment, places: &mut Vec<Place>) {
    let mut folders = env.user_dirs.clone();
    if folders.is_empty()
        && let Some(home) = &env.home
    {
        folders.extend(["Downloads", "Desktop", "Documents"].map(|name| home.join(name)));
    }
    if let Some(one_drive) = env.vars.get("OneDrive") {
        folders.extend(["Desktop", "Documents", "Downloads"].map(|name| one_drive.join(name)));
    }
    places.extend(
        folders
            .into_iter()
            .map(|path| Place::Loose { path, depth: 2 }),
    );
    // Disc images are also often left in the home folder itself.
    places.extend(
        env.home
            .iter()
            .cloned()
            .map(|path| Place::Loose { path, depth: 1 }),
    );
}

/// Mount points the search never reads: network and automounted file systems
/// can stall for a long time and are not where a game disc is.
pub fn is_network(fs: &str) -> bool {
    let fs = fs.to_ascii_lowercase();
    matches!(
        fs.as_str(),
        "nfs"
            | "nfs4"
            | "cifs"
            | "smb"
            | "smb3"
            | "smbfs"
            | "afpfs"
            | "webdav"
            | "davfs"
            | "davfs2"
            | "ftp"
            | "9p"
            | "ncpfs"
            | "afs"
            | "ceph"
            | "glusterfs"
            | "lustre"
            | "autofs"
            | "sshfs"
    ) || fs.starts_with("fuse.ssh")
        || fs.starts_with("fuse.rclone")
        || fs.starts_with("fuse.davfs")
        || fs.starts_with("nfs")
}

/// The program folders of one Wine drive, and the drive's top folder for a
/// game folder dropped straight into it (as the Windows search does for each
/// drive letter). `C:` is the prefix's `drive_c`.
pub fn wine_drive_places(drive: &Path, is_c: bool) -> Vec<Place> {
    let mut places: Vec<Place> = PROGRAM_FOLDERS
        .iter()
        .map(|name| Place::Programs {
            path: drive.join(name),
            depth: 2,
        })
        .collect();
    if !is_c {
        places.push(Place::Programs {
            path: drive.to_owned(),
            depth: 1,
        });
    }
    places
}

/// `/proc/self/mounts`: `device point type options 0 0`, with spaces and a few
/// other characters written as octal escapes.
pub fn parse_proc_mounts(text: &str) -> Vec<Mount> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split(' ');
            let _device = fields.next()?;
            let point = unescape_mount(fields.next()?);
            let fs = fields.next()?.to_owned();
            Some(Mount {
                point: PathBuf::from(point),
                fs,
            })
        })
        .collect()
}

fn unescape_mount(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'\\'
            && at + 4 <= bytes.len()
            && bytes[at + 1..at + 4]
                .iter()
                .all(|b| (b'0'..=b'7').contains(b))
        {
            let value = bytes[at + 1..at + 4]
                .iter()
                .fold(0u32, |sum, b| sum * 8 + u32::from(b - b'0'));
            out.push(value as u8);
            at += 4;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `mount` on macOS: `device on /Volumes/Name (cd9660, local, nodev, ...)`.
pub fn parse_macos_mount(text: &str) -> Vec<Mount> {
    text.lines()
        .filter_map(|line| {
            let (_, rest) = line.split_once(" on ")?;
            let options = rest.rfind(" (")?;
            let point = &rest[..options];
            let fs = rest[options + 2..]
                .split([',', ')'])
                .next()?
                .trim()
                .to_owned();
            Some(Mount {
                point: PathBuf::from(point),
                fs,
            })
        })
        .collect()
}

/// `~/.config/user-dirs.dirs`: `XDG_DOWNLOAD_DIR="$HOME/Downloads"`. Folders
/// outside the home folder are ignored.
pub fn parse_user_dirs(text: &str, home: &Path) -> Vec<PathBuf> {
    let mut found = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let wanted = match key.trim() {
            "XDG_DOWNLOAD_DIR" => 0,
            "XDG_DESKTOP_DIR" => 1,
            "XDG_DOCUMENTS_DIR" => 2,
            _ => continue,
        };
        let value = value.trim().trim_matches('"');
        let path = match value.strip_prefix("$HOME/") {
            Some(rest) => home.join(rest),
            None => PathBuf::from(value),
        };
        if path.is_absolute()
            && path.starts_with(home)
            && path != home
            && !path.components().any(|c| c.as_os_str() == "..")
        {
            found.insert(wanted, path);
        }
    }
    let mut folders: Vec<PathBuf> = found.into_values().collect();
    // A system that lists only some of the three still has the usual names.
    for name in ["Downloads", "Desktop", "Documents"] {
        let usual = home.join(name);
        if !folders.contains(&usual) {
            folders.push(usual);
        }
    }
    folders
}

/// The game folder the original installer recorded in a Wine prefix's
/// registry file (`system.reg`): the `PATH` value of
/// `Software\Wow6432Node\Infogrames Interactive\Monopoly Tycoon`. Returned as
/// the Windows path text, still to be mapped into the prefix.
pub fn wine_install_path(registry: &str) -> Option<String> {
    let mut in_section = false;
    for line in registry.lines() {
        if let Some(header) = line.strip_prefix('[') {
            let name = header.split(']').next().unwrap_or("").replace("\\\\", "\\");
            let name = name.to_ascii_lowercase();
            in_section = name == "software\\infogrames interactive\\monopoly tycoon"
                || name == "software\\wow6432node\\infogrames interactive\\monopoly tycoon";
        } else if in_section {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            if key.trim().trim_matches('"').eq_ignore_ascii_case("path") {
                let value = value.trim().strip_prefix('"')?.strip_suffix('"')?;
                return Some(value.replace("\\\\", "\\").replace("\\\"", "\""));
            }
        }
    }
    None
}

/// Splits `D:\Games\Monopoly Tycoon` into its drive letter (lower case) and
/// the folders below the drive root, ready to join onto that drive's folder
/// in the prefix. Refuses a path that climbs out with `..` or carries a
/// separator the Windows form does not have.
pub fn wine_split_path(windows_path: &str) -> Option<(char, PathBuf)> {
    let mut letters = windows_path.chars();
    let letter = letters.next().filter(char::is_ascii_alphabetic)?;
    let rest = letters.as_str().strip_prefix(":\\")?;
    let mut below = PathBuf::new();
    for part in rest.split('\\').filter(|part| !part.is_empty()) {
        if matches!(part, "." | "..") || part.contains(['/', ':']) {
            return None;
        }
        below.push(part);
    }
    Some((letter.to_ascii_lowercase(), below))
}
