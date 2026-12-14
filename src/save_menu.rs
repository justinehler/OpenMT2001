//! Host-only save destination and atomic file publication.
//! --save-dir is a read source; writes always use the selected V2 profile root.
pub mod camera_records;
pub mod camera_source;
// Date labels need chrono, which only the native game links.
#[cfg(feature = "native")]
mod modified_label;
#[cfg(feature = "native")]
pub use modified_label::format_modified_local;
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// V2 uses the campaign store's reversible profile key for save isolation.
/// The extra `saves` child is supplied by the existing slot publisher.
pub fn selected_profile_root(app_root: &Path, name: &[u8]) -> PathBuf {
    let campaign = crate::campaign_store::profile_path(app_root, name);
    profile_root_for_campaign(app_root, &campaign)
        .expect("campaign_store produced an invalid profile identity")
}

pub fn profile_root_for_campaign(app_root: &Path, campaign: &Path) -> Option<PathBuf> {
    let filename = campaign.file_name()?.to_str()?;
    let key = profile_key(filename)?;
    Some(app_root.join("profiles").join(key))
}

/// Recover only the menu's exact selected profile identity, never an arbitrary
/// save parent or a filename supplied by the saved game.
pub fn progress_for_profile_root(app_root: &Path, selected: &Path) -> Option<PathBuf> {
    let relative = selected.strip_prefix(app_root.join("profiles")).ok()?;
    let key = relative.to_str()?;
    let filename = format!("{key}.lua");
    profile_key(&filename)?;
    let progress = app_root.join("campaign").join(filename);
    (profile_root_for_campaign(app_root, &progress)?.as_path() == selected).then_some(progress)
}

fn profile_key(filename: &str) -> Option<&str> {
    let key = filename.strip_suffix(".lua")?;
    (key.len().is_multiple_of(2)
        && !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
    .then_some(key)
}

/// Old V2 releases placed all saves in one directory. Attribute a legacy
/// row only when its intact extension record 1 identifies this profile.
/// These paths are load-only: overwrite and Delete operate on scoped slots.
pub fn matching_legacy_paths(
    app_root: &Path,
    campaign_filename: &str,
) -> Result<Vec<PathBuf>, String> {
    if profile_key(campaign_filename).is_none() {
        return Ok(Vec::new());
    }
    reject_reference(app_root)?;
    let directory = app_root.join("saves");
    if directory.exists() {
        let root = fs::canonicalize(app_root).map_err(|e| {
            format!(
                "Legacy profile root: {}",
                crate::stall::name_file(app_root, e)
            )
        })?;
        let actual = fs::canonicalize(&directory).map_err(|e| {
            format!(
                "Legacy save directory: {}",
                crate::stall::name_file(&directory, e)
            )
        })?;
        reject_reference(&actual)?;
        if !actual.starts_with(root) {
            return Err("Legacy V2 save directory escapes its profile root".into());
        }
    }
    // Old releases wrote here; a successful scoped save cannot reclaim a
    // crash remnant in this different directory. Never clean import inputs.
    let _ = crate::durable_write::cleanup_stale_staging(&directory);
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(format!(
                "List legacy V2 saves: {}",
                crate::stall::name_file(&directory, error)
            ));
        }
    };
    let mut paths = Vec::new();
    for entry in entries {
        // One entry the system will not describe never hides the others.
        let Ok(entry) = entry else { continue };
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if !kind.is_file() {
            continue;
        }
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("sav"))
        {
            continue;
        }
        let Some(owner) = fs::read(&path).ok().and_then(|bytes| {
            let save = crate::save::SaveFile::parse(&bytes).ok()?;
            let extension = crate::save::extension::Extension::parse(&save).ok()??;
            extension.validate_runtime_section_set().ok()?;
            std::str::from_utf8(extension.required(1).ok()?)
                .ok()
                .map(str::to_owned)
        }) else {
            continue;
        };
        if owner == campaign_filename {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

/// Profile Delete (native 4c1fd0) removes saves belonging to that profile.
/// Re-registration repeats this cleanup so an interrupted earlier Delete
/// cannot reveal old slots. Every directory is resolved before removing its
/// known regular files; no recursive filesystem operation is used.
pub fn clear_profile_saves(app_root: &Path, name: &[u8]) -> Result<(), String> {
    crate::durable_write::source_paths::check(app_root).map_err(|e| e.to_string())?;
    reject_reference(app_root)?;
    let app = match fs::canonicalize(app_root) {
        Ok(path) => path,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("Profile save root: {error}")),
    };
    reject_reference(&app)?;
    let profiles = app_root.join("profiles");
    match fs::symlink_metadata(&profiles) {
        Ok(metadata) => {
            if !metadata.file_type().is_dir() {
                return Err("V2 profiles directory is not a regular directory".into());
            }
            let actual_profiles =
                fs::canonicalize(&profiles).map_err(|e| format!("V2 profiles directory: {e}"))?;
            if actual_profiles.parent() != Some(app.as_path()) {
                return Err("V2 profiles directory escapes the application root".into());
            }
            let selected = selected_profile_root(app_root, name);
            match fs::symlink_metadata(&selected) {
                Ok(metadata) => {
                    if !metadata.file_type().is_dir() {
                        return Err("Selected V2 profile is not a regular directory".into());
                    }
                    let actual_selected = fs::canonicalize(&selected)
                        .map_err(|e| format!("Selected V2 profile: {e}"))?;
                    if actual_selected.parent() != Some(actual_profiles.as_path()) {
                        return Err("Selected V2 profile escapes its profile directory".into());
                    }
                    let saves = selected.join("saves");
                    match fs::symlink_metadata(&saves) {
                        Ok(metadata) => {
                            if !metadata.file_type().is_dir() {
                                return Err("Selected V2 saves is not a regular directory".into());
                            }
                            let actual_saves = fs::canonicalize(&saves)
                                .map_err(|e| format!("Selected V2 saves: {e}"))?;
                            if actual_saves.parent() != Some(actual_selected.as_path()) {
                                return Err("Selected V2 saves escapes its profile".into());
                            }
                            let _storage_lock = crate::durable_write::lock_directory(&saves)
                                .map_err(|e| format!("Lock profile saves: {e}"))?;
                            let mut files = Vec::new();
                            for entry in fs::read_dir(&saves)
                                .map_err(|e| format!("List profile saves: {e}"))?
                            {
                                let entry =
                                    entry.map_err(|e| format!("List profile saves: {e}"))?;
                                let path = entry.path();
                                if entry.file_name() == ".openmt-write.lock" {
                                    continue;
                                }
                                let is_save = path
                                    .extension()
                                    .is_some_and(|ext| ext.eq_ignore_ascii_case("sav"));
                                let is_stage =
                                    path.file_name().and_then(|s| s.to_str()).is_some_and(|s| {
                                        (s.starts_with(".V2-") && s.ends_with(".tmp"))
                                            || s == ".openmt-write.tmp"
                                    });
                                // Anything else (a `.DS_Store` or `Thumbs.db` a file
                                // manager left, a folder the player made) is not
                                // the engine's: it is neither deleted nor a reason
                                // to keep the profile's real saves.
                                if !is_save && !is_stage {
                                    continue;
                                }
                                // A save-shaped name that is not a plain file (a
                                // folder, a link) is not removed here.
                                if !entry.file_type().map_err(|e| e.to_string())?.is_file() {
                                    return Err("Unexpected non-file in selected V2 saves".into());
                                }
                                files.push(path);
                            }
                            for path in files {
                                fs::remove_file(path)
                                    .map_err(|e| format!("Delete profile save: {e}"))?;
                            }
                            crate::durable_write::sync_directory(&saves)
                                .map_err(|e| format!("Sync deleted profile saves: {e}"))?;
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
                        Err(error) => return Err(format!("Inspect selected V2 saves: {error}")),
                    }
                    // Retain the saves directory and its advisory lock inode.
                    // Removing a lock would let concurrent writers use two locks.
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
                Err(error) => return Err(format!("Inspect selected V2 profile: {error}")),
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
        Err(error) => return Err(format!("Inspect V2 profiles directory: {error}")),
    }
    let filename = crate::campaign_store::profile_path(app_root, name)
        .file_name()
        .ok_or("Invalid V2 profile name")?
        .to_string_lossy()
        .into_owned();
    for path in matching_legacy_paths(app_root, &filename)? {
        if !fs::symlink_metadata(&path)
            .map_err(|e| format!("Inspect legacy profile save: {e}"))?
            .file_type()
            .is_file()
        {
            return Err("Legacy profile save is no longer a regular file".into());
        }
        fs::remove_file(path).map_err(|e| format!("Delete legacy profile save: {e}"))?;
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct Slot {
    /// Basename including `.sav`; never a path supplied by the UI.
    pub id: String,
    pub name: String,
    pub modified: Option<SystemTime>,
    pub metadata: Result<[u32; 4], String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    NewName(String),
    ExistingSlot(String),
}

/// Default number of rolling autosaves kept in each profile (`autosave.sav`,
/// `autosave-2.sav`, ..., `autosave-5.sav`).
pub const DEFAULT_AUTOSAVE_RING_SIZE: usize = 5;

/// Fixed filename for F5/F9 quick-save slots in each profile's `saves/` folder.
pub const QUICKSAVE_FILENAME: &str = "quicksave.sav";

/// Return the 1-based ring position (`1` for `autosave.sav`, `2` for
/// `autosave-2.sav`, etc.) if `name` belongs to the rolling autosave ring.
pub fn autosave_ring_slot(name: &str) -> Option<usize> {
    let stem = name
        .rsplit_once('.')
        .filter(|(_, ext)| ext.eq_ignore_ascii_case("sav"))
        .map_or(name, |(stem, _)| stem);
    if stem.eq_ignore_ascii_case("autosave") {
        return Some(1);
    }
    const PREFIX_LEN: usize = "autosave-".len();
    if stem.len() > PREFIX_LEN
        && stem.is_char_boundary(PREFIX_LEN)
        && stem[..PREFIX_LEN].eq_ignore_ascii_case("autosave-")
    {
        let suffix = &stem[PREFIX_LEN..];
        if !suffix.starts_with('0')
            && suffix.bytes().all(|b| b.is_ascii_digit())
            && let Ok(slot) = suffix.parse::<usize>()
            && slot >= 2
        {
            return Some(slot);
        }
    }
    None
}

/// Windows/NTFS enumeration used by 497660 and 494ac0 compares upper-case
/// names ordinally. Use UTF-16 units, without locale collation or expanding
/// characters such as sharp S into multiple letters. Non-ASCII uses Rust's
/// single-character upper-case mappings as a deterministic portable fallback
/// for the original volume's NTFS upper-case table.
pub fn compare_save_names(left: &str, right: &str) -> std::cmp::Ordering {
    fn folded(name: &str) -> impl Iterator<Item = u16> + '_ {
        name.chars().flat_map(|character| {
            let mut uppercase = character.to_uppercase();
            let first = uppercase.next().unwrap();
            let simple = if uppercase.next().is_none() {
                first
            } else {
                character
            };
            let mut units = [0; 2];
            let len = simple.encode_utf16(&mut units).len();
            units.into_iter().take(len)
        })
    }
    folded(left)
        .cmp(folded(right))
        // Case-only duplicates cannot occur on NTFS, but can on other hosts.
        .then_with(|| left.as_bytes().cmp(right.as_bytes()))
}

/// Display order for Save/Load lists: ordinal name order with rolling autosave
/// ring entries grouped together chronologically (`autosave.sav`,
/// `autosave-2.sav`, ..., `autosave-5.sav`, newest first).
pub fn compare_save_entries(left: &str, right: &str) -> std::cmp::Ordering {
    let left_slot = autosave_ring_slot(left);
    let right_slot = autosave_ring_slot(right);
    let left_primary = if left_slot.is_some() {
        "autosave.sav"
    } else {
        left
    };
    let right_primary = if right_slot.is_some() {
        "autosave.sav"
    } else {
        right
    };
    compare_save_names(left_primary, right_primary)
        .then_with(|| left_slot.cmp(&right_slot))
        .then_with(|| compare_save_names(left, right))
}

/// Enumerate only writable V2-profile saves for the in-game Save Game panel.
/// Original import directories remain load-only, even when the Load Game
/// panel presents them alongside V2 slots.
pub fn list_slots(profile_root: &Path) -> Result<Vec<Slot>, String> {
    reject_reference(profile_root)?;
    if !profile_root.exists() {
        return Ok(Vec::new());
    }
    let root = fs::canonicalize(profile_root).map_err(|e| {
        format!(
            "Save profile root: {}",
            crate::stall::name_file(profile_root, e)
        )
    })?;
    reject_reference(&root)?;
    let directory = root.join("saves");
    if !directory.exists() {
        return Ok(Vec::new());
    }
    let canonical = fs::canonicalize(&directory)
        .map_err(|e| format!("Save directory: {}", crate::stall::name_file(&directory, e)))?;
    reject_reference(&canonical)?;
    if !canonical.starts_with(&root) {
        return Err("V2 save directory escapes its profile root".into());
    }
    // Both Save and Load panels enumerate here, including after a restart.
    // A busy or unwritable directory must remain readable; cleanup is optional.
    let _ = crate::durable_write::cleanup_stale_staging(&canonical);
    let mut slots = Vec::new();
    for entry in fs::read_dir(&canonical)
        .map_err(|e| format!("List V2 saves: {}", crate::stall::name_file(&canonical, e)))?
    {
        // One entry the system will not describe never hides the others.
        let Ok(entry) = entry else { continue };
        // Refuse links and subdirectories, including links into original inputs.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if !kind.is_file() {
            continue;
        }
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("sav"))
        {
            continue;
        }
        let Some(id) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Some(name) = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .map(str::to_owned)
        else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let modified = entry
            .metadata()
            .ok()
            .and_then(|metadata| metadata.modified().ok());
        let metadata = (|| {
            let bytes = fs::read(&path)
                .map_err(|e| format!("Read saved game: {}", crate::stall::name_file(&path, e)))?;
            crate::save::read_level_metadata(&bytes)
        })();
        slots.push(Slot {
            id,
            name,
            modified,
            metadata,
        });
    }
    slots.sort_by(|left, right| compare_save_entries(&left.id, &right.id));
    Ok(slots)
}

fn reject_reference(path: &Path) -> Result<(), String> {
    if path.components().any(|component| {
        let name = component.as_os_str().to_string_lossy();
        name.eq_ignore_ascii_case("Original Distribution")
            || name.eq_ignore_ascii_case("Original Game Evidence")
    }) {
        return Err("Save destination is inside immutable original reference inputs".into());
    }
    Ok(())
}

fn writable_directory(profile_root: &Path) -> Result<PathBuf, String> {
    crate::durable_write::source_paths::check(profile_root).map_err(|e| e.to_string())?;
    reject_reference(profile_root)?;
    let root = if profile_root.exists() {
        fs::canonicalize(profile_root).map_err(|e| format!("Save profile root: {e}"))?
    } else {
        let ancestor = profile_root
            .ancestors()
            .find(|path| path.exists())
            .ok_or("Save profile root has no existing ancestor")?;
        reject_reference(&fs::canonicalize(ancestor).map_err(|e| format!("Save ancestor: {e}"))?)?;
        crate::durable_write::create_directories(profile_root)
            .map_err(|e| format!("Create V2 profile root: {e}"))?;
        fs::canonicalize(profile_root).map_err(|e| format!("Save profile root: {e}"))?
    };
    reject_reference(&root)?;
    let directory = root.join("saves");
    if directory.exists() {
        reject_reference(
            &fs::canonicalize(&directory).map_err(|e| format!("Save directory: {e}"))?,
        )?;
    }
    crate::durable_write::create_directories(&directory)
        .map_err(|e| format!("Create V2 save directory: {e}"))?;
    let canonical = fs::canonicalize(&directory).map_err(|e| format!("Save directory: {e}"))?;
    reject_reference(&canonical)?;
    if !canonical.starts_with(&root) {
        return Err("V2 save directory escapes its profile root".into());
    }
    Ok(canonical)
}
/// Test and programmatic export helper: allocate a unique V2 slot without a
/// dialog name. Production Save Game uses `write_target` after confirmation.
#[cfg(any(test, feature = "test-support"))]
pub fn write_new(profile_root: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    crate::save::SaveFile::parse(bytes)?;
    let canonical = writable_directory(profile_root)?;
    let stamp = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| format!("Save clock: {e}"))?
        .as_millis();
    for sequence in 0..1000u32 {
        let name = format!("V2-{stamp}-{sequence:03}");
        let destination = canonical.join(format!("{name}.sav"));
        let mut stage = crate::durable_write::PreparedWrite::new(&destination)
            .map_err(|e| format!("Create V2 save: {e}"))?;
        stage
            .write_and_sync(bytes)
            .map_err(|e| format!("Write V2 save: {e}"))?;
        match stage.publish(false) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("Publish V2 save: {error}")),
        }
        return Ok(destination);
    }
    Err("Unable to allocate a unique V2 save slot".into())
}

/// The only save-name length the original has: the name field's 128-byte
/// hard cap (443aa0). Its 155 px width limit (496250) is an input rule.
pub const NAME_CAP: usize = 128;

/// Whether two save filenames name the same file on a case-insensitive file
/// system (Windows, macOS by default). Those fold accented letters as well,
/// so `CAFÉ.sav` and `café.sav` are one file there.
pub fn same_file_name(a: &str, b: &str) -> bool {
    a.chars()
        .flat_map(char::to_lowercase)
        .eq(b.chars().flat_map(char::to_lowercase))
}

/// Every refusal of a typed save name begins with this, so a screen that shows
/// the refusal can tell it from a failed write: the first says what to change
/// in the name, the second to free disk space or check the folder.
const NAME_REFUSAL: &str = "That name ";
/// Whether `error` (as returned by `write_target`, with or without the
/// "Save failed: " lead) is a refusal of the typed name, not a write failure.
pub fn is_name_refusal(error: &str) -> bool {
    error
        .strip_prefix("Save failed: ")
        .unwrap_or(error)
        .starts_with(NAME_REFUSAL)
}

/// `new_name` is a typed name, which must be Windows-1252 text like the
/// field's. An existing slot's stem is already a real file (an imported V2
/// save may have any Unicode name), so only its length is checked.
fn validate_stem(name: &str, new_name: bool) -> Result<(), String> {
    if name.is_empty() {
        return Err("That name is empty. Type a name for the save.".into());
    }
    if name == "." || name == ".." {
        return Err("That name is only dots, which file names cannot be.".into());
    }
    // 4965c0 appends the extension before writing, so a trailing dot or space
    // in the typed stem is inside the final filename and is allowed.
    let filename = format!("{name}.sav");
    if filename
        .chars()
        .any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
    {
        return Err("That name has a character file names cannot hold: < > : \" / \\ | ? *".into());
    }
    if new_name
        && name
            .chars()
            .any(|c| crate::code_page::windows_1252(c).is_none())
    {
        return Err(
            "That name has a letter the game cannot store. Use Western European letters.".into(),
        );
    }
    // One code-page byte per character; an unmapped character in an
    // imported stem stands for its `?` byte.
    if name.chars().count() > NAME_CAP {
        return Err(format!(
            "That name is too long. Use at most {NAME_CAP} characters."
        ));
    }
    // Most file systems allow 255 bytes per name, counted in UTF-8 on
    // Linux and macOS: 128 accented letters need 256.
    if filename.len() > 255 {
        return Err("That name is too long for the file system. Use a shorter one.".into());
    }
    // The same on every system, so a save can move between machines.
    let device = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    let device_bytes = device.as_bytes();
    if ["CON", "PRN", "AUX", "NUL"]
        .iter()
        .any(|reserved| device.eq_ignore_ascii_case(reserved))
        || (device_bytes.len() == 4
            && (device_bytes[..3].eq_ignore_ascii_case(b"COM")
                || device_bytes[..3].eq_ignore_ascii_case(b"LPT"))
            && device_bytes[3].is_ascii_digit()
            && device_bytes[3] != b'0')
    {
        return Err(
            "That name is reserved by Windows (CON, PRN, AUX, NUL, COM1, LPT1 ...).".into(),
        );
    }
    Ok(())
}

/// Publish a dialog-selected name or replace one listed V2 slot. Native
/// 4bbe30 uses CreateFileA(CREATE_ALWAYS) after dialog acceptance; staging
/// first preserves the previous complete file when serialization or I/O fails.
pub fn write_target(profile_root: &Path, target: &Target, bytes: &[u8]) -> Result<PathBuf, String> {
    write_target_inner(profile_root, target, bytes, None)
}
pub fn write_target_from_snapshot(
    profile_root: &Path,
    target: &Target,
    bytes: &[u8],
    source: &camera_source::Reader,
    snapshot: &camera_source::Snapshot,
) -> Result<PathBuf, String> {
    write_target_inner(profile_root, target, bytes, Some((source, snapshot)))
}
fn write_target_inner(
    profile_root: &Path,
    target: &Target,
    bytes: &[u8],
    source: Option<(&camera_source::Reader, &camera_source::Snapshot)>,
) -> Result<PathBuf, String> {
    crate::save::SaveFile::parse(bytes)?;
    let name = match target {
        Target::NewName(name) => name.as_str(),
        Target::ExistingSlot(id) => {
            let (stem, extension) = id
                .rsplit_once('.')
                .ok_or("Selected save slot has no .sav suffix")?;
            if !extension.eq_ignore_ascii_case("sav") {
                return Err("Selected save slot has no .sav suffix".into());
            }
            stem
        }
    };
    validate_stem(name, matches!(target, Target::NewName(_)))?;
    let existing = list_slots(profile_root)?;
    let destination_id = match target {
        Target::NewName(_) => {
            if existing.iter().any(|slot| same_file_name(&slot.name, name)) {
                return Err("That name is already used by another saved game.".into());
            }
            format!("{name}.sav")
        }
        Target::ExistingSlot(id) => {
            if !existing.iter().any(|slot| slot.id == id.as_str()) {
                return Err("Selected V2 save slot is no longer available".into());
            }
            id.clone()
        }
    };
    let directory = writable_directory(profile_root)?;
    let destination = directory.join(&destination_id);
    let mut stage = crate::durable_write::PreparedWrite::new(&destination)
        .map_err(|e| format!("Create V2 save: {e}"))?;
    stage
        .write_and_sync(bytes)
        .map_err(|e| format!("Write V2 save: {e}"))?;
    let publish = || {
        stage
            .publish(matches!(target, Target::ExistingSlot(_)))
            .map_err(|e| format!("Publish V2 save: {e}"))
    };
    match source {
        Some((reader, snapshot)) => reader.with_live(snapshot, publish),
        None => publish(),
    }?;
    Ok(destination)
}

/// Recoverable save attempts never become simulation failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutosaveFailure {
    MissingSelectedProfile,
    UnsupportedCamera,
    UnsupportedState(String),
    Encoding(String),
    Storage(String),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutosaveStatus {
    Saved(PathBuf),
    Failed {
        destination: Option<PathBuf>,
        error: AutosaveFailure,
    },
}

/// The selected worker profile is bound before preparation. This temporary is
/// opened before native producer mutations and never truncates the old slot.
/// Only owned bytes and this destination cross the encode callback boundary.
pub struct PreparedAutosave {
    stage: crate::durable_write::PreparedWrite,
    destination: PathBuf,
    previous: Option<fs::Metadata>,
    ring_size: usize,
}
fn fixed_slot_metadata(path: &Path, label: &str) -> Result<Option<fs::Metadata>, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_file() => Ok(Some(metadata)),
        Ok(_) => Err(format!(
            "{label} destination must be a regular file, not a link or directory"
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("Inspect {label} destination: {error}")),
    }
}
fn same_autosave_file(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if a.dev() != b.dev() || a.ino() != b.ino() {
            return false;
        }
    }
    a.len() == b.len() && a.modified().ok() == b.modified().ok()
}
fn existing_fixed_slot(
    directory: &Path,
    target_name: &str,
    label: &str,
) -> Result<Option<PathBuf>, String> {
    let mut destination = None;
    for entry in fs::read_dir(directory).map_err(|e| format!("List {label} directory: {e}"))? {
        let entry = entry.map_err(|e| e.to_string())?;
        if let Some(name) = entry.file_name().to_str()
            && name.eq_ignore_ascii_case(target_name)
        {
            if destination.is_some() {
                return Err(format!("{label} fixed slot has case-colliding filenames"));
            }
            destination = Some(entry.path());
        }
    }
    if let Some(path) = &destination {
        let _ = fixed_slot_metadata(path, label)?;
    }
    Ok(destination)
}
fn fixed_slot_destination(
    directory: &Path,
    target_name: &str,
    label: &str,
) -> Result<PathBuf, String> {
    Ok(existing_fixed_slot(directory, target_name, label)?
        .unwrap_or_else(|| directory.join(target_name)))
}
fn autosave_destination(directory: &Path) -> Result<PathBuf, String> {
    fixed_slot_destination(directory, "autosave.sav", "Autosave")
}
fn rotate_autosave_ring(directory: &Path, slot1: &Path, ring_size: usize) -> Result<(), String> {
    if ring_size <= 1 {
        return Ok(());
    }
    // Inspect slots 2..=ring_size up to the first empty slot (or the ring cap).
    // Validating every touched slot up front ensures a bad entry (symlink,
    // directory, case collision) refuses cleanly before any file is moved.
    let mut slots: Vec<Option<PathBuf>> = Vec::with_capacity(ring_size + 1);
    slots.push(None);
    slots.push(Some(slot1.to_path_buf()));
    let mut limit = ring_size;
    for index in 2..=ring_size {
        let name = format!("autosave-{index}.sav");
        let existing = existing_fixed_slot(directory, &name, "Autosave")?;
        let empty = existing.is_none();
        slots.push(existing);
        if empty {
            limit = index;
            break;
        }
    }
    // Shift from the highest occupied source down to slot 1 so every move is a
    // single atomic same-directory rename.
    for index in (1..limit).rev() {
        let source = slots[index]
            .as_ref()
            .ok_or("Autosave ring source slot disappeared")?;
        let destination = slots[index + 1]
            .clone()
            .unwrap_or_else(|| directory.join(format!("autosave-{}.sav", index + 1)));
        crate::durable_write::replace_file(source, &destination)
            .map_err(|e| format!("Rotate autosave ring: {e}"))?;
    }
    Ok(())
}
impl PreparedAutosave {
    pub fn prepare(selected_profile_root: &Path) -> Result<Self, String> {
        Self::prepare_with_ring_size(selected_profile_root, DEFAULT_AUTOSAVE_RING_SIZE)
    }
    pub fn prepare_with_ring_size(
        selected_profile_root: &Path,
        ring_size: usize,
    ) -> Result<Self, String> {
        if ring_size == 0 {
            return Err("Autosave ring size must be at least 1".into());
        }
        // Reuse the manual publisher's reference/containment and directory
        // checks. Reject case collisions and nonregular fixed-slot entries.
        let directory = writable_directory(selected_profile_root)?;
        let destination = autosave_destination(&directory)?;
        let previous = fixed_slot_metadata(&destination, "Autosave")?;
        let stage = crate::durable_write::PreparedWrite::new(&destination)
            .map_err(|e| format!("Create V2 save: {e}"))?;
        Ok(Self {
            stage,
            destination,
            previous,
            ring_size,
        })
    }
    pub fn destination(&self) -> &Path {
        &self.destination
    }
    pub fn publish(self, bytes: Vec<u8>) -> Result<PathBuf, String> {
        self.publish_inner(bytes, None)
    }
    pub fn publish_from_snapshot(
        self,
        bytes: Vec<u8>,
        source: &camera_source::Reader,
        snapshot: &camera_source::Snapshot,
    ) -> Result<PathBuf, String> {
        self.publish_inner(bytes, Some((source, snapshot)))
    }
    fn publish_inner(
        mut self,
        bytes: Vec<u8>,
        source: Option<(&camera_source::Reader, &camera_source::Snapshot)>,
    ) -> Result<PathBuf, String> {
        crate::save::SaveFile::parse(&bytes)?;
        self.stage
            .write_and_sync(&bytes)
            .map_err(|e| format!("Write V2 save: {e}"))?;
        let publish = || {
            let directory = self
                .destination
                .parent()
                .ok_or("Autosave slot has no directory")?;
            if autosave_destination(directory)? != self.destination {
                return Err("Autosave slot changed during capture; prior file preserved".into());
            }
            let now = fixed_slot_metadata(&self.destination, "Autosave")?;
            let replace_existing = match (&self.previous, &now) {
                (None, None) => false,
                (Some(before), Some(after)) if same_autosave_file(before, after) => true,
                _ => {
                    return Err("Autosave slot changed during capture; prior file preserved".into());
                }
            };
            self.stage
                .verify_staging_exists()
                .map_err(|e| format!("Publish V2 save: {e}"))?;
            if replace_existing && self.ring_size > 1 {
                rotate_autosave_ring(directory, &self.destination, self.ring_size)?;
                self.stage
                    .publish(false)
                    .map_err(|e| format!("Publish V2 save: {e}"))
            } else {
                self.stage
                    .publish(replace_existing)
                    .map_err(|e| format!("Publish V2 save: {e}"))
            }
        };
        match source {
            Some((reader, snapshot)) => reader.with_live(snapshot, publish),
            None => publish(),
        }?;
        Ok(self.destination.clone())
    }
}

/// Locate the active profile's existing `quicksave.sav` without creating any
/// directory or file. Returns `Ok(None)` if no quick-save exists yet.
pub fn quicksave_path(profile_root: &Path) -> Result<Option<PathBuf>, String> {
    reject_reference(profile_root)?;
    if !profile_root.exists() {
        return Ok(None);
    }
    let root = fs::canonicalize(profile_root).map_err(|e| {
        format!(
            "Save profile root: {}",
            crate::stall::name_file(profile_root, e)
        )
    })?;
    reject_reference(&root)?;
    let directory = root.join("saves");
    if !directory.exists() {
        return Ok(None);
    }
    let canonical = fs::canonicalize(&directory)
        .map_err(|e| format!("Save directory: {}", crate::stall::name_file(&directory, e)))?;
    reject_reference(&canonical)?;
    if !canonical.starts_with(&root) {
        return Err("V2 save directory escapes its profile root".into());
    }
    existing_fixed_slot(&canonical, QUICKSAVE_FILENAME, "Quick-save")
}

/// Atomically publish `quicksave.sav` inside `profile_root/saves/`.
pub fn write_quicksave(profile_root: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    write_quicksave_inner(profile_root, bytes, None)
}

/// Atomically publish `quicksave.sav` while verifying the live UI camera
/// snapshot epoch has not retired.
pub fn write_quicksave_from_snapshot(
    profile_root: &Path,
    bytes: &[u8],
    source: &camera_source::Reader,
    snapshot: &camera_source::Snapshot,
) -> Result<PathBuf, String> {
    write_quicksave_inner(profile_root, bytes, Some((source, snapshot)))
}

fn write_quicksave_inner(
    profile_root: &Path,
    bytes: &[u8],
    source: Option<(&camera_source::Reader, &camera_source::Snapshot)>,
) -> Result<PathBuf, String> {
    crate::save::SaveFile::parse(bytes)?;
    let directory = writable_directory(profile_root)?;
    let destination = fixed_slot_destination(&directory, QUICKSAVE_FILENAME, "Quick-save")?;
    let previous = fixed_slot_metadata(&destination, "Quick-save")?;
    let mut stage = crate::durable_write::PreparedWrite::new(&destination)
        .map_err(|e| format!("Create V2 save: {e}"))?;
    stage
        .write_and_sync(bytes)
        .map_err(|e| format!("Write V2 save: {e}"))?;
    let publish = || {
        if fixed_slot_destination(&directory, QUICKSAVE_FILENAME, "Quick-save")? != destination {
            return Err("Quick-save slot changed during capture; prior file preserved".into());
        }
        let now = fixed_slot_metadata(&destination, "Quick-save")?;
        let replace_existing = match (&previous, &now) {
            (None, None) => false,
            (Some(before), Some(after)) if same_autosave_file(before, after) => true,
            _ => {
                return Err("Quick-save slot changed during capture; prior file preserved".into());
            }
        };
        stage
            .publish(replace_existing)
            .map_err(|e| format!("Publish V2 save: {e}"))
    };
    match source {
        Some((reader, snapshot)) => reader.with_live(snapshot, publish),
        None => publish(),
    }?;
    Ok(destination)
}
/// Called only after the Save Game panel's original 497c70 confirmation.
/// The opaque ID must still name a regular file in the writable V2 profile.
pub fn delete_slot(profile_root: &Path, id: &str) -> Result<(), String> {
    if !list_slots(profile_root)?.iter().any(|slot| slot.id == id) {
        return Err("Selected V2 save slot is no longer available".into());
    }
    let path = writable_directory(profile_root)?.join(id);
    if !fs::symlink_metadata(&path)
        .map_err(|e| format!("Inspect V2 save: {e}"))?
        .file_type()
        .is_file()
    {
        return Err("Selected V2 save slot is no longer a regular file".into());
    }
    crate::durable_write::remove(&path).map_err(|e| format!("Delete V2 save: {e}"))
}

/// Preserve untouched native camera bytes when available; replace only the
/// recovered view triples 4c/58/64 with the live retained frontend pose.
/// Without prior records, initialize a stationary camera using 0x4e0700.
pub fn cameras(
    prior: Option<[[u8; 196]; 2]>,
    camera: crate::flyby::CameraSample,
) -> Result<[[u8; 196]; 2], String> {
    if camera
        .eye
        .into_iter()
        .chain(camera.target)
        .chain(camera.up)
        .any(|v| !v.is_finite())
        || camera.up == [0.; 3]
    {
        return Err("Cannot save an invalid camera pose".into());
    }
    let mut rows = match prior {
        Some(rows) => rows,
        None => camera_records::stationary(camera)?,
    };
    for row in &mut rows {
        for (at, values) in [(0x4c, camera.eye), (0x58, camera.target), (0x64, camera.up)] {
            for (i, value) in values.into_iter().enumerate() {
                row[at + i * 4..at + i * 4 + 4].copy_from_slice(&value.to_le_bytes());
            }
        }
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn camera_without_live_owner_initializes_flight_fields() {
        let camera = crate::flyby::CameraSample {
            eye: [100., 120., 100.],
            target: [0.; 3],
            up: [0., 1., 0.],
            vertical_fov: 0.7,
        };
        let rows = cameras(None, camera).unwrap();
        for row in rows {
            let mut primary = crate::camera::primary::Primary::decode(row).unwrap();
            primary
                .flight(
                    crate::camera::primary::FlightInput {
                        enabled: true,
                        delta: [1, 1],
                        ..Default::default()
                    },
                    &mut crate::x87::portable_trig::PortableTrig,
                )
                .unwrap();
            let f = |at| f32::from_le_bytes(row[at..at + 4].try_into().unwrap());
            assert_eq!(f(0xa0), 100.);
            assert_eq!(f(0xa4), 200.);
            assert_eq!(i32::from_le_bytes(row[0x9c..0xa0].try_into().unwrap()), 50);
            assert_eq!(&row[0x70..0x73], &[1, 1, 0]);
            assert_eq!(i32::from_le_bytes(row[0x74..0x78].try_into().unwrap()), 10);
            assert_eq!(f(0x7c), std::f32::consts::FRAC_PI_2);
            assert_eq!(
                &row[0x4c..0x70],
                &cameras(Some([[0; 196]; 2]), camera).unwrap()[0][0x4c..0x70]
            );
        }
    }

    #[test]
    fn save_names_use_uppercase_ordinal_order_with_bytewise_ties() {
        let mut names = ["cherry", "apple", "Banana", "_x", "1a", "APPLE", "Apple"];
        names.sort_by(|a, b| compare_save_names(a, b));
        assert_eq!(
            names,
            ["1a", "APPLE", "Apple", "apple", "Banana", "cherry", "_x"]
        );
        assert!(compare_save_names("éclair", "Êclair").is_lt());
        assert!(compare_save_names("éclair", "Éclair").is_gt());
        assert!(
            compare_save_names("ß", "SS").is_gt(),
            "do not expand uppercase"
        );
        assert!(
            compare_save_names("\u{10000}", "\u{e000}").is_lt(),
            "UTF-16 ordinal order"
        );
    }

    #[test]
    fn selected_profile_progress_identity_roundtrips_without_save_path_authority() {
        let root = Path::new("work/identity-fixture");
        for name in [b"Alice".as_slice(), b"B ob", b"\xff"] {
            let selected = selected_profile_root(root, name);
            assert_eq!(
                progress_for_profile_root(root, &selected),
                Some(crate::campaign_store::profile_path(root, name))
            );
        }
        for invalid in [
            "profiles",
            "profiles/",
            "profiles/zz",
            "profiles/a",
            "profiles/41/saves",
            "profiles/41/../42",
            "elsewhere/41",
        ] {
            assert!(
                progress_for_profile_root(root, &root.join(invalid)).is_none(),
                "{invalid}"
            );
        }
        assert!(progress_for_profile_root(root, Path::new("work/other/profiles/41")).is_none());
    }
    const TERMINATOR: [u8; 8] = [255, 255, 255, 255, 0, 0, 0, 0];
    #[test]
    fn selected_profiles_isolate_save_overwrite_delete_and_legacy_rows() {
        let scratch_app = crate::fixtures::ScratchDirectory::new("PROFILE_SAVES");
        let app = scratch_app.0.clone();
        fs::create_dir_all(&app).unwrap();
        let alice = selected_profile_root(&app, b"Alice");
        let bob = selected_profile_root(&app, b"Bob");
        assert_ne!(alice, bob);
        let native = |cash: u32| {
            let mut bytes = Vec::new();
            bytes.extend_from_slice(&0x2000u32.to_le_bytes());
            bytes.extend_from_slice(&16u32.to_le_bytes());
            for word in [7u32, 12, cash, 3] {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
            bytes.extend_from_slice(&TERMINATOR);
            bytes
        };
        let alice_path =
            write_target(&alice, &Target::NewName("Shared".into()), &native(10)).unwrap();
        let bob_path = write_target(&bob, &Target::NewName("Shared".into()), &native(20)).unwrap();
        assert_eq!(list_slots(&alice).unwrap()[0].metadata, Ok([7, 12, 10, 3]));
        assert_eq!(list_slots(&bob).unwrap()[0].metadata, Ok([7, 12, 20, 3]));
        write_target(
            &alice,
            &Target::ExistingSlot("Shared.sav".into()),
            &native(30),
        )
        .unwrap();
        assert_eq!(list_slots(&alice).unwrap()[0].metadata, Ok([7, 12, 30, 3]));
        assert_eq!(list_slots(&bob).unwrap()[0].metadata, Ok([7, 12, 20, 3]));
        delete_slot(&bob, "Shared.sav").unwrap();
        assert!(alice_path.exists() && !bob_path.exists());
        assert!(delete_slot(&bob, "Shared.sav").is_err());

        // A shared-directory save from an earlier V2 release remains intact,
        // visible only for the owner recorded in its extension and load-only.
        let legacy_directory = app.join("saves");
        fs::create_dir_all(&legacy_directory).unwrap();
        let mut legacy = native(40);
        let owner = crate::campaign_store::profile_path(&app, b"Alice")
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let records = (1..=13)
            .map(|tag| {
                (
                    tag,
                    if tag == 1 {
                        owner.as_bytes().to_vec()
                    } else {
                        Vec::new()
                    },
                )
            })
            .collect::<Vec<_>>();
        crate::save::extension::append(&mut legacy, &records).unwrap();
        let legacy_path = legacy_directory.join("Earlier.sav");
        fs::write(&legacy_path, &legacy).unwrap();
        assert_eq!(
            matching_legacy_paths(&app, &owner).unwrap(),
            vec![legacy_path.clone()]
        );
        let bob_owner = crate::campaign_store::profile_path(&app, b"Bob")
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(matching_legacy_paths(&app, &bob_owner).unwrap().is_empty());
        assert!(delete_slot(&alice, "Earlier.sav").is_err());
        assert_eq!(fs::read(&legacy_path).unwrap(), legacy);
        let bob_again = write_target(&bob, &Target::NewName("Keep".into()), &native(50)).unwrap();
        let mut bob_legacy = native(60);
        let bob_records = (1..=13)
            .map(|tag| {
                (
                    tag,
                    if tag == 1 {
                        bob_owner.as_bytes().to_vec()
                    } else {
                        Vec::new()
                    },
                )
            })
            .collect::<Vec<_>>();
        crate::save::extension::append(&mut bob_legacy, &bob_records).unwrap();
        let bob_legacy_path = legacy_directory.join("Bob earlier.sav");
        fs::write(&bob_legacy_path, &bob_legacy).unwrap();
        let unattributed = legacy_directory.join("Unattributed.sav");
        fs::write(&unattributed, native(70)).unwrap();
        clear_profile_saves(&app, b"Alice").unwrap();
        assert!(!alice_path.exists() && !legacy_path.exists());
        assert!(bob_again.exists() && bob_legacy_path.exists() && unattributed.exists());
        assert!(list_slots(&alice).unwrap().is_empty());
        assert!(matching_legacy_paths(&app, &owner).unwrap().is_empty());
        // Recreating the same name begins with no stale slot identity.
        write_target(&alice, &Target::NewName("New".into()), &native(80)).unwrap();
        assert_eq!(list_slots(&alice).unwrap().len(), 1);
        fs::remove_dir_all(app).unwrap();
    }
    #[test]
    fn deleting_a_profile_removes_its_saves_and_ignores_stray_files_a_file_manager_left() {
        let scratch_app = crate::fixtures::ScratchDirectory::new("PROFILE_STRAYS");
        let app = scratch_app.0.clone();
        fs::create_dir_all(&app).unwrap();
        let alice = selected_profile_root(&app, b"Alice");
        let saves = alice.join("saves");
        fs::create_dir_all(&saves).unwrap();
        let strays = [".DS_Store", "Thumbs.db", "desktop.ini", "notes.txt"];
        for name in strays {
            fs::write(saves.join(name), b"not the engine's").unwrap();
        }
        fs::create_dir(saves.join("My backups")).unwrap();
        fs::write(saves.join("My backups/keep.txt"), b"mine").unwrap();
        fs::write(saves.join("a.sav"), TERMINATOR).unwrap();
        fs::write(saves.join("B.SAV"), TERMINATOR).unwrap();
        fs::write(saves.join(".V2-half.tmp"), b"half").unwrap();
        fs::write(saves.join(".openmt-write.tmp"), b"half").unwrap();
        fs::write(saves.join(".openmt-write.lock"), b"").unwrap();

        clear_profile_saves(&app, b"Alice").unwrap();

        for gone in ["a.sav", "B.SAV", ".V2-half.tmp", ".openmt-write.tmp"] {
            assert!(!saves.join(gone).exists(), "{gone} should be deleted");
        }
        for kept in strays {
            assert!(saves.join(kept).is_file(), "{kept} is not ours to delete");
        }
        assert!(saves.join("My backups/keep.txt").is_file());
        assert!(saves.join(".openmt-write.lock").is_file());
        assert!(list_slots(&alice).unwrap().is_empty());
    }
    #[cfg(unix)]
    #[test]
    fn a_save_shaped_link_still_refuses_the_whole_delete_before_removing_anything() {
        let scratch_app = crate::fixtures::ScratchDirectory::new("PROFILE_LINKS");
        let app = scratch_app.0.clone();
        fs::create_dir_all(&app).unwrap();
        let alice = selected_profile_root(&app, b"Alice");
        let saves = alice.join("saves");
        fs::create_dir_all(&saves).unwrap();
        fs::write(saves.join("a.sav"), TERMINATOR).unwrap();
        std::os::unix::fs::symlink(&app, saves.join("link.sav")).unwrap();
        assert!(clear_profile_saves(&app, b"Alice").is_err());
        assert!(saves.join("a.sav").is_file());
    }
    #[test]
    fn reference_roots_are_rejected_before_creating_files() {
        for root in [
            "Original Distribution/saves",
            "original game evidence/nested",
        ] {
            assert!(
                write_new(Path::new(root), &TERMINATOR)
                    .unwrap_err()
                    .contains("immutable")
            );
        }
    }
    #[test]
    fn publication_produces_complete_distinct_loadable_slots() {
        let scratch = crate::fixtures::ScratchDirectory::new("SAVE_PUBLICATION");
        let root = scratch.0.clone();
        let first = write_new(&root, &TERMINATOR).unwrap();
        let second = write_new(&root, &TERMINATOR).unwrap();
        assert_ne!(first, second);
        assert_eq!(fs::read(&first).unwrap(), TERMINATOR);
        assert_eq!(fs::read(&second).unwrap(), TERMINATOR);
        fs::remove_file(first).unwrap();
        fs::remove_file(second).unwrap();
        let _ = fs::remove_dir(root.join("saves"));
        let _ = fs::remove_dir(root);
    }

    #[test]
    fn save_dialog_lists_only_profile_slots_with_metadata() {
        let scratch_root = crate::fixtures::ScratchDirectory::new("SAVE_LIST");
        let root = scratch_root.0.clone();
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&0x2000u32.to_le_bytes());
        bytes.extend_from_slice(&16u32.to_le_bytes());
        for word in [7u32, 12, 120.5f32.to_bits(), 3] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes.extend_from_slice(&TERMINATOR);
        let path = write_new(&root, &bytes).unwrap();
        fs::write(root.join("saves").join("notes.txt"), b"not a save").unwrap();
        let slots = list_slots(&root).unwrap();
        assert_eq!(slots.len(), 1);
        assert_eq!(
            slots[0].id,
            path.file_name().unwrap().to_string_lossy().to_string()
        );
        assert_eq!(
            slots[0].name,
            path.file_stem().unwrap().to_string_lossy().to_string()
        );
        assert_eq!(slots[0].metadata, Ok([7, 12, 120.5f32.to_bits(), 3]));
        assert!(slots[0].modified.is_some());
        assert!(
            list_slots(Path::new("Original Distribution/saves"))
                .unwrap_err()
                .contains("immutable")
        );
        assert!(
            delete_slot(Path::new("Original Distribution/saves"), &slots[0].id)
                .unwrap_err()
                .contains("immutable")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn named_save_requires_explicit_existing_slot_for_atomic_replace() {
        let scratch_root = crate::fixtures::ScratchDirectory::new("SAVE_NAMED");
        let root = scratch_root.0.clone();
        let with_cash = |cash: u32| {
            let mut bytes = Vec::new();
            bytes.extend_from_slice(&0x2000u32.to_le_bytes());
            bytes.extend_from_slice(&16u32.to_le_bytes());
            for word in [7u32, 12, cash, 3] {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
            bytes.extend_from_slice(&TERMINATOR);
            bytes
        };
        let first = with_cash(120.5f32.to_bits());
        let revised = with_cash(97.25f32.to_bits());
        let path = write_target(
            &root,
            &Target::NewName("test1-inprogressgame".into()),
            &first,
        )
        .unwrap();
        assert_eq!(fs::read(&path).unwrap(), first);
        assert!(
            write_target(
                &root,
                &Target::NewName("test1-inprogressgame".into()),
                &revised
            )
            .unwrap_err()
            .contains("already used")
        );
        assert_eq!(fs::read(&path).unwrap(), first);
        assert!(
            write_target(
                &root,
                &Target::ExistingSlot("../test1-inprogressgame.sav".into()),
                &revised
            )
            .is_err()
        );
        assert!(write_target(&root, &Target::NewName("CON".into()), &revised).is_err());
        // 443aa0's 128-byte cap counts code-page bytes, one per character.
        assert!(
            write_target(&root, &Target::NewName("x".repeat(129)), &revised)
                .unwrap_err()
                .contains("too long. Use at most 128")
        );
        assert!(
            write_target(&root, &Target::NewName("\u{4e2d}".into()), &revised)
                .unwrap_err()
                .contains("Western European")
        );
        // 126 accented letters are 252 UTF-8 bytes: with `.sav`, past the
        // 255 bytes Linux and macOS allow in one name.
        assert!(
            write_target(&root, &Target::NewName("\u{e9}".repeat(126)), &revised)
                .unwrap_err()
                .contains("file system")
        );
        assert_eq!(fs::read(&path).unwrap(), first);
        let id = list_slots(&root).unwrap().remove(0).id;
        assert_eq!(
            write_target(&root, &Target::ExistingSlot(id), &revised).unwrap(),
            path
        );
        assert_eq!(fs::read(&path).unwrap(), revised);
        assert_eq!(
            list_slots(&root).unwrap()[0].metadata,
            Ok([7, 12, 97.25f32.to_bits(), 3])
        );
        assert!(delete_slot(&root, "../test1-inprogressgame.sav").is_err());
        assert_eq!(fs::read(&path).unwrap(), revised);
        delete_slot(&root, "test1-inprogressgame.sav").unwrap();
        assert!(list_slots(&root).unwrap().is_empty());

        for name in ["x".repeat(128), "\u{e9}".repeat(125)] {
            let path = write_target(&root, &Target::NewName(name.clone()), &first).unwrap();
            assert_eq!(path.file_name().unwrap(), format!("{name}.sav").as_str());
            delete_slot(&root, &format!("{name}.sav")).unwrap();
        }
        // A name that differs only in case, accented letters included, is
        // the same file on Windows and macOS.
        write_target(&root, &Target::NewName("caf\u{e9}".into()), &first).unwrap();
        assert!(
            write_target(&root, &Target::NewName("CAF\u{c9}".into()), &revised)
                .unwrap_err()
                .contains("already used")
        );
        // An imported save's Unicode stem is already a file: it may be
        // rewritten though a typed name could not use it.
        let imported = root.join("saves").join("\u{4e2d}.sav");
        fs::write(&imported, &first).unwrap();
        write_target(
            &root,
            &Target::ExistingSlot("\u{4e2d}.sav".into()),
            &revised,
        )
        .unwrap();
        assert_eq!(fs::read(&imported).unwrap(), revised);
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod autosave_writer_tests;
#[cfg(test)]
mod name_refusal_tests;
