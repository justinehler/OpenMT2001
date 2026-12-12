//! Offline original Multiplayer catalog and portable tag18 metadata only.
//! No interpreter, UI, Session or save-container policy. Additive checksums are
//! noncryptographic provenance; external receipts, not this record, pin SHA256.
use std::{
    fs::{self, File, Metadata},
    io::Read,
    path::{Path, PathBuf},
};

pub const MAX_MAPS: usize = 256;
pub const MAX_BASENAME: usize = 255;
/// The map name that adds nothing to the level. It is the only launch on
/// content without a map picker, where each network hub runs its own map.
pub const NO_OVERLAY: &str = "empty.lua";
/// Modern bounded input policy, not a recovered original byte limit.
pub const MAX_SOURCE_LEN: u32 = 1024 * 1024;
/// Optional read-only subdirectory inside the user data directory scanned for
/// player-supplied `.lua` skirmish maps.
pub const CUSTOM_MAPS_DIR: &str = "maps";
const V6_HEADER: usize = 28;

/// Path to the optional read-only user custom maps folder inside `user_data`.
pub fn custom_maps_dir(user_data: &Path) -> PathBuf {
    user_data.join(CUSTOM_MAPS_DIR)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapOrigin {
    BuiltIn,
    Custom,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MapIdentity {
    LegacyEmpty,
    Named {
        basename: String,
        checksum: u32,
        source_len: u32,
    },
    MaterializedUnknown,
}
#[derive(Clone, Debug)]
pub struct ResolvedMap {
    pub identity: MapIdentity,
    pub bytes: Vec<u8>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    pub level_id: u32,
    pub target: f32,
    pub map: MapIdentity,
}
#[derive(Debug)]
pub struct Catalog {
    names: Vec<String>,
    origins: Vec<MapOrigin>,
    custom_dir: Option<PathBuf>,
    hub_owned: bool,
}

fn basename(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.len() > MAX_BASENAME
        || !name.is_ascii()
        || !name.to_ascii_lowercase().ends_with(".lua")
        || name.starts_with('.')
        || name.ends_with([' ', '.'])
        || name.bytes().any(|b| {
            !b.is_ascii_graphic() && b != b' '
                || matches!(
                    b,
                    b'%' | b'/' | b'\\' | b':' | b'<' | b'>' | b'"' | b'|' | b'?' | b'*'
                )
        })
        || name == "intromap.lua"
    {
        return Err("unsafe or excluded Skirmish map basename".into());
    }
    // Avoid Windows device paths even when researching on Unix.
    let stem = name.split('.').next().unwrap().to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix)
                .is_some_and(|n| n.len() == 1 && matches!(n.as_bytes()[0], b'1'..=b'9'))
        })
    {
        return Err("reserved map basename".into());
    }
    Ok(())
}
fn metadata(path: &Path, directory: bool) -> Result<Metadata, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if meta.file_type().is_symlink()
        || if directory {
            !meta.is_dir()
        } else {
            !meta.is_file()
        }
    {
        return Err(format!(
            "map input is a symlink or wrong file type: {}",
            path.display()
        ));
    }
    if !directory && meta.len() > u64::from(MAX_SOURCE_LEN) {
        return Err(format!(
            "map source exceeds bounded input limit: {}",
            path.display()
        ));
    }
    Ok(meta)
}
/// Windows logical component lookup, refusing case ambiguity and symlinks.
fn child(parent: &Path, logical: &str, directory: bool) -> Result<PathBuf, String> {
    let path =
        find(parent, logical)?.ok_or_else(|| format!("missing map path component {logical}"))?;
    metadata(&path, directory)?;
    Ok(path)
}
/// The case-insensitive entry for `logical`, or `None` when there is none.
fn find(parent: &Path, logical: &str) -> Result<Option<PathBuf>, String> {
    metadata(parent, true)?;
    let mut found = None;
    for entry in fs::read_dir(parent).map_err(|e| crate::stall::name_file(parent, e).to_string())? {
        let entry = entry.map_err(|e| crate::stall::name_file(parent, e).to_string())?;
        if entry
            .file_name()
            .to_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(logical))
        {
            if found.is_some() {
                return Err(format!("ambiguous map path component {logical}"));
            }
            found = Some(entry.path());
        }
    }
    Ok(found)
}
fn maps_root(scripts: &Path) -> Result<PathBuf, String> {
    metadata(scripts, true)?;
    let root = scripts
        .canonicalize()
        .map_err(|e| crate::stall::name_file(scripts, e).to_string())?;
    let maps = child(&root, "MAPS", true)?;
    if !maps
        .canonicalize()
        .map_err(|e| crate::stall::name_file(&maps, e).to_string())?
        .starts_with(&root)
    {
        return Err("map directory escapes supplied scripts root".into());
    }
    Ok(maps)
}
fn same_file(a: &Metadata, b: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        a.dev() == b.dev() && a.ino() == b.ino()
    }
    #[cfg(not(unix))]
    {
        a.len() == b.len() && a.modified().ok() == b.modified().ok()
    }
}
fn read_launch(maps: &Path, name: &str) -> Result<Vec<u8>, String> {
    let path = child(maps, name, false)?;
    let before = metadata(&path, false)?;
    let maps_canonical = maps
        .canonicalize()
        .map_err(|e| crate::stall::name_file(maps, e).to_string())?;
    if path
        .canonicalize()
        .map_err(|e| crate::stall::name_file(&path, e).to_string())?
        .parent()
        != Some(maps_canonical.as_path())
    {
        return Err("map launch source escapes MAPS".into());
    }
    let file = File::open(&path).map_err(|e| crate::stall::name_file(&path, e).to_string())?;
    let opened = file
        .metadata()
        .map_err(|e| crate::stall::name_file(&path, e).to_string())?;
    if !opened.is_file() || !same_file(&before, &opened) {
        return Err("map source changed during open".into());
    }
    let mut bytes = Vec::new();
    file.take(u64::from(MAX_SOURCE_LEN) + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| crate::stall::name_file(&path, e).to_string())?;
    let after = metadata(&path, false)?;
    if bytes.len() > MAX_SOURCE_LEN as usize
        || !same_file(&before, &after)
        || before.len() != bytes.len() as u64
        || after.len() != bytes.len() as u64
        || before.modified().ok() != after.modified().ok()
    {
        return Err("map source exceeds limit or changed during read".into());
    }
    Ok(bytes)
}
/// Read a single validated custom map directly from `custom_dir` (read-only),
/// enforcing non-symlink, directory confinement, `MAX_SOURCE_LEN`, and
/// TOCTOU stability.
fn read_custom_launch(custom_dir: &Path, name: &str) -> Result<Vec<u8>, String> {
    basename(name)?;
    metadata(custom_dir, true)?;
    let dir_canonical = custom_dir
        .canonicalize()
        .map_err(|e| crate::stall::name_file(custom_dir, e).to_string())?;
    let path = dir_canonical.join(name);
    let before = metadata(&path, false)?;
    if path
        .canonicalize()
        .map_err(|e| crate::stall::name_file(&path, e).to_string())?
        .parent()
        != Some(dir_canonical.as_path())
    {
        return Err("custom map launch source escapes maps folder".into());
    }
    let file = File::open(&path).map_err(|e| crate::stall::name_file(&path, e).to_string())?;
    let opened = file
        .metadata()
        .map_err(|e| crate::stall::name_file(&path, e).to_string())?;
    if !opened.is_file() || !same_file(&before, &opened) {
        return Err("custom map source changed during open".into());
    }
    let mut bytes = Vec::new();
    file.take(u64::from(MAX_SOURCE_LEN) + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| crate::stall::name_file(&path, e).to_string())?;
    let after = metadata(&path, false)?;
    if bytes.len() > MAX_SOURCE_LEN as usize
        || !same_file(&before, &after)
        || before.len() != bytes.len() as u64
        || after.len() != bytes.len() as u64
        || before.modified().ok() != after.modified().ok()
    {
        return Err("custom map source exceeds limit or changed during read".into());
    }
    Ok(bytes)
}
/// Read-only scan of an optional user `maps/` directory.
/// Missing, unreadable, symlinked, or non-directory paths are gracefully ignored.
/// Invalid filenames, symlinks, subdirectories, oversized files, and names
/// colliding (ASCII case-insensitively) with built-in maps are safely skipped.
fn scan_custom_maps(dir: &Path, builtin: &[String]) -> Option<(PathBuf, Vec<String>)> {
    let dir_meta = fs::symlink_metadata(dir).ok()?;
    if dir_meta.file_type().is_symlink() || !dir_meta.is_dir() {
        return None;
    }
    let canonical_dir = dir.canonicalize().ok()?;
    let entries = fs::read_dir(&canonical_dir).ok()?;
    let mut candidates = Vec::new();
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if !name.to_ascii_lowercase().ends_with(".lua") {
            continue;
        }
        if name.eq_ignore_ascii_case("intromap.lua") {
            continue;
        }
        if check_name(&name).is_err() {
            continue;
        }
        if metadata(&entry.path(), false).is_err() {
            continue;
        }
        if builtin.iter().any(|b| b.eq_ignore_ascii_case(&name)) {
            continue;
        }
        candidates.push(name);
    }
    candidates.sort_by(|a, b| {
        a.to_ascii_lowercase()
            .cmp(&b.to_ascii_lowercase())
            .then(a.cmp(b))
    });
    let mut deduped: Vec<String> = Vec::with_capacity(candidates.len());
    let remaining_cap = MAX_MAPS.saturating_sub(builtin.len());
    for name in candidates {
        if deduped.len() >= remaining_cap {
            break;
        }
        if deduped.iter().any(|kept| kept.eq_ignore_ascii_case(&name)) {
            continue;
        }
        deduped.push(name);
    }
    Some((canonical_dir, deduped))
}
/// This content's map picker, `MAPS/Multiplayer`. Versions before 1.4 have
/// none: their network hubs choose the city's map themselves.
fn picker_folder(scripts: &Path) -> Result<Option<PathBuf>, String> {
    metadata(scripts, true)?;
    let root = scripts
        .canonicalize()
        .map_err(|e| crate::stall::name_file(scripts, e).to_string())?;
    let Some(maps) = find(&root, "MAPS")? else {
        return Ok(None);
    };
    let Some(picker) = find(&maps, "Multiplayer")? else {
        return Ok(None);
    };
    metadata(&picker, true)?;
    Ok(Some(picker))
}
/// Content without a picker can only play [`NO_OVERLAY`]; it has no other
/// map to load, send or receive.
fn hub_map_only(name: &str) -> Result<(), String> {
    if name == NO_OVERLAY {
        return Ok(());
    }
    Err(format!(
        "this game version has no multiplayer maps, so it cannot load {name}"
    ))
}
/// Refuses any map name that is not one plain `.lua` file name: no path
/// separators, no leading dot (so no `..`), no drive or device names.
pub fn check_name(name: &str) -> Result<(), String> {
    basename(name)
}
/// The checksum of this player's copy of a multiplayer map, as the original
/// computes it before joining (0x48d850), or `None` when the copy is missing.
/// The launch copy `MAPS/<name>` is what is summed and later loaded, as in the
/// original; a map is present only when the picker also lists it. Content
/// without a picker adds no map, which sums to zero.
pub fn local_checksum(scripts: &Path, name: &str) -> Result<Option<u32>, String> {
    basename(name)?;
    if picker_folder(scripts)?.is_none() {
        hub_map_only(name)?;
        return Ok(Some(crate::network::map_transfer::checksum(&[])));
    }
    let maps = maps_root(scripts)?;
    let picker = child(&maps, "Multiplayer", true)?;
    if find(&picker, name)?.is_none() || find(&maps, name)?.is_none() {
        return Ok(None);
    }
    // The picker is present here, so no absent-folder notice can arise.
    let catalog =
        Catalog::discover_for(scripts, crate::executable::release::Release::Unrecognized)?;
    let Some(local_name) = catalog
        .names()
        .iter()
        .find(|local| local.eq_ignore_ascii_case(name))
    else {
        return Ok(None);
    };
    let map = catalog.resolve(scripts, local_name)?;
    Ok(Some(crate::network::map_transfer::checksum(&map.bytes)))
}
/// Checksum lookup that checks built-in maps first and then optionally checks
/// the player's custom `maps/` directory. Peers without a custom map still
/// receive `Ok(None)`, preserving multiplayer checksum mismatch warnings.
pub fn local_checksum_with_custom(
    scripts: &Path,
    custom_dir: Option<&Path>,
    name: &str,
) -> Result<Option<u32>, String> {
    if let Some(sum) = local_checksum(scripts, name)? {
        return Ok(Some(sum));
    }
    let Some(custom_dir) = custom_dir else {
        return Ok(None);
    };
    let catalog = Catalog::discover_with_custom(
        scripts,
        crate::executable::release::Release::Unrecognized,
        Some(custom_dir),
    )?;
    let Some(local_name) = catalog
        .names()
        .iter()
        .find(|local| local.eq_ignore_ascii_case(name))
    else {
        return Ok(None);
    };
    let map = catalog.resolve(scripts, local_name)?;
    Ok(Some(crate::network::map_transfer::checksum(&map.bytes)))
}
/// The bytes the authority sends for a map request: its own
/// `MAPS/Multiplayer/<name>`, or `MAPS/Multiplayer/empty.lua` when that is
/// missing (0x450870). The flag reports the fallback, which the original
/// announces with an error notice. Content without a picker sends the empty
/// map it plays.
pub fn transfer_source(scripts: &Path, name: &str) -> Result<(Vec<u8>, bool), String> {
    basename(name)?;
    if picker_folder(scripts)?.is_none() {
        hub_map_only(name)?;
        return Ok((vec![], false));
    }
    let maps = maps_root(scripts)?;
    let picker = child(&maps, "Multiplayer", true)?;
    match find(&picker, name)? {
        Some(_) => Ok((read_launch(&picker, name)?, false)),
        None => Ok((read_launch(&picker, "empty.lua")?, true)),
    }
}
impl Catalog {
    /// Dedicated flat class only. Portable ASCII case-folded sort + raw tie-break
    /// is a modern deterministic choice, not original FindFirstFile order.
    /// Tests only: the release is unknown, so an absent picker is noticed.
    /// Game code must say which release it runs (`discover_for`), or an older
    /// version that never had the folder would raise a banner.
    #[cfg(test)]
    pub(crate) fn discover(scripts: &Path) -> Result<Self, String> {
        Self::discover_for(scripts, crate::executable::release::Release::Unrecognized)
    }
    /// A game version that never shipped the picker folder is complete without
    /// it, so only a version that did ship it raises a notice for its absence.
    pub fn discover_for(
        scripts: &Path,
        release: crate::executable::release::Release,
    ) -> Result<Self, String> {
        Self::discover_with_custom(scripts, release, None)
    }
    /// Discover built-in maps and optionally append validated read-only custom
    /// `.lua` maps from `custom_dir` (e.g. `<user_data>/maps/`). Built-in maps
    /// always take precedence and are never overwritten.
    pub fn discover_with_custom(
        scripts: &Path,
        release: crate::executable::release::Release,
        custom_dir: Option<&Path>,
    ) -> Result<Self, String> {
        let Some(picker) = picker_folder(scripts)? else {
            if release.expects_map_picker() {
                crate::content_notice::once(
                    crate::content_notice::Feature::Maps,
                    "The multiplayer map folder is missing from this game's files, so the map choice is unavailable.",
                );
            }
            return Ok(Self {
                names: vec![],
                origins: vec![],
                custom_dir: None,
                hub_owned: true,
            });
        };
        let maps = maps_root(scripts)?;
        let mut names = Vec::<String>::new();
        for entry in
            fs::read_dir(&picker).map_err(|e| crate::stall::name_file(&picker, e).to_string())?
        {
            let entry = entry.map_err(|e| crate::stall::name_file(&picker, e).to_string())?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| "non-UTF8 map directory entry")?;
            // Match the safe portable *.lua class; never recurse into directories.
            if !name.to_ascii_lowercase().ends_with(".lua") {
                continue;
            }
            let meta = fs::symlink_metadata(entry.path())
                .map_err(|e| crate::stall::name_file(&entry.path(), e).to_string())?;
            if meta.file_type().is_symlink() {
                return Err("symlink in map catalog".into());
            }
            if meta.is_dir() {
                continue;
            }
            if name == "intromap.lua" {
                continue;
            }
            basename(&name)?;
            metadata(&entry.path(), false)?;
            if names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
                return Err("case-ambiguous map catalog".into());
            }
            if names.len() == MAX_MAPS {
                return Err("map catalog exceeds256 entries".into());
            }
            // Enumeration identity and launch input are deliberately separate.
            if find(&maps, &name)?.is_none() {
                crate::content_notice::once(
                    crate::content_notice::Feature::Maps,
                    "Map selector omits entries whose launch file is absent.",
                );
                continue;
            }
            child(&maps, &name, false)?;
            names.push(name);
        }
        names.sort_by(|a, b| {
            a.to_ascii_lowercase()
                .cmp(&b.to_ascii_lowercase())
                .then(a.cmp(b))
        });
        let mut origins = vec![MapOrigin::BuiltIn; names.len()];
        let mut retained_custom_dir = None;
        if let Some(dir) = custom_dir
            && let Some((canonical, custom_names)) = scan_custom_maps(dir, &names)
            && !custom_names.is_empty()
        {
            origins.extend(std::iter::repeat_n(MapOrigin::Custom, custom_names.len()));
            names.extend(custom_names);
            retained_custom_dir = Some(canonical);
        }
        Ok(Self {
            names,
            origins,
            custom_dir: retained_custom_dir,
            hub_owned: false,
        })
    }
    /// An empty selector admits only the historical no-overlay launch. The
    /// selected older hub remains responsible for constructing its own map.
    pub fn resolve_launch(&self, scripts: &Path, name: &str) -> Result<ResolvedMap, String> {
        if self.hub_owned && name == NO_OVERLAY {
            return Ok(ResolvedMap {
                identity: MapIdentity::LegacyEmpty,
                bytes: vec![],
            });
        }
        self.resolve(scripts, name)
    }
    /// Whether this content has no map picker, so each level sets its own map.
    pub fn hub_owned(&self) -> bool {
        self.hub_owned
    }
    pub fn names(&self) -> &[String] {
        &self.names
    }
    pub fn origin(&self, index: usize) -> Option<MapOrigin> {
        self.origins.get(index).copied()
    }
    pub fn is_custom(&self, name: &str) -> bool {
        self.names
            .iter()
            .position(|n| n == name)
            .and_then(|i| self.origins.get(i))
            .is_some_and(|origin| *origin == MapOrigin::Custom)
    }
    pub fn custom_names(&self) -> impl Iterator<Item = &str> {
        self.names
            .iter()
            .zip(&self.origins)
            .filter_map(|(name, origin)| (*origin == MapOrigin::Custom).then_some(name.as_str()))
    }
    /// Display label for the Skirmish map picker: built-in maps show their
    /// bare original filename, while custom user maps are prefixed `[Custom] `.
    pub fn display_label(&self, index: usize) -> Option<String> {
        let name = self.names.get(index)?;
        match self.origins.get(index).copied() {
            Some(MapOrigin::Custom) => Some(format!("[Custom] {name}")),
            _ => Some(name.clone()),
        }
    }
    pub fn default_index(&self) -> Option<usize> {
        self.names
            .iter()
            .position(|n| n == "empty.lua")
            .or_else(|| (!self.names.is_empty()).then_some(0))
    }
    /// Recheck exact catalog membership, confinement and separate launch input.
    /// Read once; caller executes THESE owned bytes, never reopens a UI promise.
    pub fn resolve(&self, scripts: &Path, name: &str) -> Result<ResolvedMap, String> {
        basename(name)?;
        let Some(index) = self.names.iter().position(|n| n == name) else {
            return Err("map is not in selected catalog".into());
        };
        let bytes = match self.origins.get(index).copied() {
            Some(MapOrigin::Custom) => {
                let custom_dir = self
                    .custom_dir
                    .as_deref()
                    .ok_or("custom map directory missing")?;
                read_custom_launch(custom_dir, name)?
            }
            _ => {
                let maps = maps_root(scripts)?;
                let picker = child(&maps, "Multiplayer", true)?;
                child(&picker, name, false)?;
                read_launch(&maps, name)?
            }
        };
        let identity = if name == "empty.lua" && bytes.is_empty() {
            MapIdentity::LegacyEmpty
        } else {
            MapIdentity::Named {
                basename: name.into(),
                checksum: bytes
                    .iter()
                    .fold(0u32, |sum, b| sum.wrapping_add(u32::from(*b))),
                source_len: bytes.len() as u32,
            }
        };
        Ok(ResolvedMap { identity, bytes })
    }
}
impl Selection {
    fn validate(&self) -> Result<(), String> {
        if !(300000..=300006).contains(&self.level_id) || !self.target.is_finite() {
            return Err("invalid offline NET selection".into());
        }
        if let MapIdentity::Named {
            basename: name,
            source_len,
            ..
        } = &self.map
        {
            basename(name)?;
            if *source_len > MAX_SOURCE_LEN {
                return Err("map provenance source length exceeds limit".into());
            }
        }
        Ok(())
    }
    /// v5: exactly[level,targetbits,0,1]. v6:28-byte LE header
    /// [level,targetbits,kind,1,source_len,checksum,basename_len] + raw basename.
    /// kind1 Named; kind2 MaterializedUnknown (all tail words zero).
    pub fn encode(&self, version: u32) -> Result<Vec<u8>, String> {
        self.validate()?;
        let (kind, len, sum, name) = match (&self.map, version) {
            (MapIdentity::LegacyEmpty, 5) => (0, 0, 0, ""),
            (
                MapIdentity::Named {
                    basename,
                    checksum,
                    source_len,
                },
                6,
            ) => (1, *source_len, *checksum, basename.as_str()),
            (MapIdentity::MaterializedUnknown, 6) => (2, 0, 0, ""),
            _ => {
                return Err(
                    "map identity cannot be represented in requested metadata version".into(),
                );
            }
        };
        let mut bytes = Vec::new();
        for word in [self.level_id, self.target.to_bits(), kind, 1] {
            bytes.extend(word.to_le_bytes());
        }
        if version == 6 {
            for word in [len, sum, name.len() as u32] {
                bytes.extend(word.to_le_bytes());
            }
            bytes.extend(name.as_bytes());
        }
        Ok(bytes)
    }
    pub fn decode(version: u32, bytes: &[u8]) -> Result<Self, String> {
        if !matches!(version, 5 | 6)
            || (version == 5 && bytes.len() != 16)
            || (version == 6 && !(V6_HEADER..=V6_HEADER + MAX_BASENAME).contains(&bytes.len()))
        {
            return Err("invalid map selection record length/version".into());
        }
        let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        if word(12) != 1 {
            return Err("map selection is not offline1".into());
        }
        let map = if version == 5 {
            if word(8) != 0 {
                return Err("unsupported legacy map capability".into());
            }
            MapIdentity::LegacyEmpty
        } else {
            let source_len = word(16);
            let checksum = word(20);
            let n = usize::try_from(word(24)).map_err(|_| "map name length outside host range")?;
            if n > MAX_BASENAME || V6_HEADER.checked_add(n) != Some(bytes.len()) {
                return Err("map selection has invalid name length/trailing data".into());
            }
            match word(8) {
                1 if n > 0 => MapIdentity::Named {
                    basename: std::str::from_utf8(&bytes[V6_HEADER..])
                        .map_err(|_| "map basename is not UTF8")?
                        .into(),
                    checksum,
                    source_len,
                },
                2 if n == 0 && source_len == 0 && checksum == 0 => MapIdentity::MaterializedUnknown,
                _ => return Err("unsupported named/materialized map capability".into()),
            }
        };
        let selection = Self {
            level_id: word(0),
            target: f32::from_bits(word(4)),
            map,
        };
        selection.validate()?;
        Ok(selection)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) struct Fixture(pub(super) PathBuf);
    impl Fixture {
        pub(super) fn new() -> Self {
            let path = crate::fixtures::unique_scratch("SKIRMISH_MAPS");
            fs::create_dir(path.join("Maps")).unwrap();
            fs::create_dir(path.join("Maps/Multiplayer")).unwrap();
            Self(path)
        }
        fn pair(&self, name: &str, bytes: &[u8]) {
            fs::write(self.0.join("Maps/Multiplayer").join(name), bytes).unwrap();
            fs::write(self.0.join("Maps").join(name), bytes).unwrap();
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn dedicated_catalog_default_order_and_actual_fresh_bytes() {
        let f = Fixture::new();
        f.pair("z.lua", b"picker");
        f.pair("A.lua", b"a");
        fs::write(f.0.join("Maps/root-only.lua"), b"not selectable").unwrap();
        fs::create_dir(f.0.join("Maps/Multiplayer/directory.lua")).unwrap();
        fs::write(f.0.join("Maps/Multiplayer/intromap.lua"), b"excluded").unwrap();
        let c = Catalog::discover(&f.0).unwrap();
        assert_eq!(c.names(), ["A.lua", "z.lua"]);
        assert_eq!(c.default_index(), Some(0));
        // Picker payload is not the executed bytes. A launch edit before resolve
        // is read and returned honestly, not claimed to match an old UI checksum.
        fs::write(f.0.join("Maps/z.lua"), [255, 2, 7]).unwrap();
        let resolved = c.resolve(&f.0, "z.lua").unwrap();
        assert_eq!(resolved.bytes, [255, 2, 7]);
        assert_eq!(
            resolved.identity,
            MapIdentity::Named {
                basename: "z.lua".into(),
                checksum: 264,
                source_len: 3
            }
        );
        assert!(c.resolve(&f.0, "root-only.lua").is_err());
        assert!(c.resolve(&f.0, "../z.lua").is_err());
        f.pair("empty.lua", b"");
        let c = Catalog::discover(&f.0).unwrap();
        assert_eq!(c.names()[c.default_index().unwrap()], "empty.lua");
        assert_eq!(
            c.resolve(&f.0, "empty.lua").unwrap().identity,
            MapIdentity::LegacyEmpty
        );
        fs::write(f.0.join("Maps/empty.lua"), b"x").unwrap();
        assert!(matches!(
            c.resolve(&f.0, "empty.lua").unwrap().identity,
            MapIdentity::Named { .. }
        ));
        fs::remove_file(f.0.join("Maps/z.lua")).unwrap();
        assert!(c.resolve(&f.0, "z.lua").is_err());
        assert_eq!(
            Catalog::discover(&f.0).unwrap().names(),
            ["A.lua", "empty.lua"]
        );
        let empty = Fixture::new();
        let c = Catalog::discover(&empty.0).unwrap();
        assert!(c.names().is_empty());
        assert_eq!(c.default_index(), None);
    }
    #[test]
    fn unsafe_ambiguous_oversized_and_over_cap_refuse() {
        for name in [
            "x%.lua", "../x.lua", "x\\y.lua", "x:y.lua", "x\0.lua", "é.lua", ".lua", "CON.lua",
        ] {
            assert!(basename(name).is_err(), "{name:?}");
        }
        assert!(basename(&format!("{}.lua", "a".repeat(252))).is_err());
        let f = Fixture::new();
        f.pair("a.lua", b"");
        f.pair("A.lua", b"");
        // Case-sensitive filesystems exercise Windows logical ambiguity.
        if fs::read_dir(f.0.join("Maps/Multiplayer")).unwrap().count() == 2 {
            assert!(Catalog::discover(&f.0).is_err());
        }
        let f = Fixture::new();
        f.pair("large.lua", b"");
        File::options()
            .write(true)
            .open(f.0.join("Maps/large.lua"))
            .unwrap()
            .set_len(u64::from(MAX_SOURCE_LEN) + 1)
            .unwrap();
        assert!(Catalog::discover(&f.0).is_err());
        let f = Fixture::new();
        for i in 0..MAX_MAPS {
            f.pair(&format!("m{i:03}.lua"), b"");
        }
        assert_eq!(Catalog::discover(&f.0).unwrap().names().len(), 256);
        f.pair("overflow.lua", b"");
        assert!(Catalog::discover(&f.0).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn symlinked_picker_launch_and_directory_are_not_inputs() {
        use std::os::unix::fs::symlink;
        let f = Fixture::new();
        f.pair("ok.lua", b"x");
        let c = Catalog::discover(&f.0).unwrap();
        fs::remove_file(f.0.join("Maps/ok.lua")).unwrap();
        symlink(f.0.join("Maps/Multiplayer/ok.lua"), f.0.join("Maps/ok.lua")).unwrap();
        assert!(c.resolve(&f.0, "ok.lua").is_err());
        let f = Fixture::new();
        f.pair("ok.lua", b"x");
        symlink(
            f.0.join("Maps/ok.lua"),
            f.0.join("Maps/Multiplayer/link.lua"),
        )
        .unwrap();
        assert!(Catalog::discover(&f.0).is_err());
        let f = Fixture::new();
        fs::rename(f.0.join("Maps/Multiplayer"), f.0.join("actual")).unwrap();
        symlink(f.0.join("actual"), f.0.join("Maps/Multiplayer")).unwrap();
        assert!(Catalog::discover(&f.0).is_err());
    }
    #[test]
    fn metadata_legacy_golden_named_unknown_and_cold_without_source() {
        // Literal golden v5 NET1,2500.0,map0,offline1; no encoder-built oracle.
        let golden = [
            0xe1, 0x93, 0x04, 0x00, 0x00, 0x40, 0x1c, 0x45, 0, 0, 0, 0, 1, 0, 0, 0,
        ];
        let legacy = Selection::decode(5, &golden).unwrap();
        assert_eq!(legacy.level_id, 300001);
        assert_eq!(legacy.target, 2500.);
        assert_eq!(legacy.map, MapIdentity::LegacyEmpty);
        assert_eq!(legacy.encode(5).unwrap(), golden);
        assert!(legacy.encode(6).is_err());
        let named = Selection {
            level_id: 300001,
            target: 2500.,
            map: MapIdentity::Named {
                basename: "monopolymap.lua".into(),
                checksum: 12345,
                source_len: 222,
            },
        };
        let bytes = named.encode(6).unwrap();
        assert_eq!(bytes.len(), 28 + 15);
        assert_eq!(&bytes[8..16], &[1, 0, 0, 0, 1, 0, 0, 0]);
        assert_eq!(&bytes[16..28], &[222, 0, 0, 0, 57, 48, 0, 0, 15, 0, 0, 0]);
        assert_eq!(Selection::decode(6, &bytes).unwrap(), named);
        assert!(named.encode(5).is_err()); // no unknown/nonempty -> legacy map0 alias
        let unknown = Selection {
            map: MapIdentity::MaterializedUnknown,
            ..legacy
        };
        let bytes = unknown.encode(6).unwrap();
        assert_eq!(bytes.len(), 28);
        assert_eq!(&bytes[16..], &[0; 12]);
        assert_eq!(Selection::decode(6, &bytes).unwrap(), unknown);
        assert!(unknown.encode(5).is_err());
        // Codec intentionally does no source resolution; cold restore can retain
        // named provenance without installed files or replaying a development map.
        let directory = Fixture::new();
        drop(directory);
        assert_eq!(
            Selection::decode(6, &named.encode(6).unwrap()).unwrap(),
            named
        );
    }
    #[test]
    fn metadata_rejects_malformed_capability_lengths_targets_and_paths() {
        let good = Selection {
            level_id: 300006,
            target: 10.,
            map: MapIdentity::Named {
                basename: "a.lua".into(),
                checksum: 0,
                source_len: 0,
            },
        }
        .encode(6)
        .unwrap();
        for (at, value) in [
            (0, 299999),
            (4, f32::NAN.to_bits()),
            (8, 0),
            (12, 0),
            (16, MAX_SOURCE_LEN + 1),
            (24, u32::MAX),
        ] {
            let mut b = good.clone();
            b[at..at + 4].copy_from_slice(&value.to_le_bytes());
            assert!(Selection::decode(6, &b).is_err());
        }
        let mut trailing = good.clone();
        trailing.push(0);
        assert!(Selection::decode(6, &trailing).is_err());
        for end in 0..good.len() {
            assert!(Selection::decode(6, &good[..end]).is_err());
        }
        let mut path = good.clone();
        path[28] = b'%';
        assert!(Selection::decode(6, &path).is_err());
        let mut unknown = good.clone();
        unknown[8..12].copy_from_slice(&2u32.to_le_bytes());
        assert!(Selection::decode(6, &unknown).is_err());
        assert!(Selection::decode(7, &good).is_err());
        assert!(Selection::decode(5, &good).is_err());
    }
    #[test]
    #[ignore = "requires supplied patched original OPENMT2001_SCRIPTS; no Lua execution"]
    fn supplied_25_catalog_and_monopolymap_owned_launch_bytes() {
        let root = crate::fixtures::path("SCRIPTS");
        let catalog = Catalog::discover(&root).unwrap();
        assert_eq!(catalog.names().len(), 25);
        assert_eq!(
            catalog.names()[catalog.default_index().unwrap()],
            "empty.lua"
        );
        assert!(catalog.names().iter().any(|s| s == "jonmap011.lua"));
        assert!(
            !catalog
                .names()
                .iter()
                .any(|s| s == "intromap.lua" || s == "tempmap.lua")
        );
        // Read player-supplied bytes; original Lua payload is never bundled.
        let maps = maps_root(&root).unwrap();
        let expected = fs::read(child(&maps, "monopolymap.lua", false).unwrap()).unwrap();
        assert_eq!(expected.len(), 222);
        let resolved = catalog.resolve(&root, "monopolymap.lua").unwrap();
        assert_eq!(resolved.bytes, expected);
        assert_eq!(
            resolved.identity,
            MapIdentity::Named {
                basename: "monopolymap.lua".into(),
                checksum: expected.iter().map(|b| u32::from(*b)).sum(),
                source_len: 222
            }
        );
        let picker = child(&maps, "Multiplayer", true).unwrap();
        for name in catalog.names() {
            let resolved = catalog.resolve(&root, name).unwrap();
            assert_eq!(
                resolved.bytes,
                fs::read(child(&picker, name, false).unwrap()).unwrap(),
                "{name}"
            );
        }
    }
}

#[cfg(test)]
mod older_content_tests {
    use super::*;
    #[test]
    fn missing_picker_is_noticed_only_for_a_release_that_shipped_it() {
        use crate::executable::{notice::Report, release::Release};
        for (release, noticed) in [
            (Release::V1_0, false),
            (Release::V1_2, false),
            (Release::V1_3, false),
            (Release::V1_4, true),
            (Release::Unrecognized, true),
        ] {
            let f = tests::Fixture::new();
            fs::remove_dir(f.0.join("Maps/Multiplayer")).unwrap();
            let report = Report::default();
            let _scope = report.enter();
            let catalog = Catalog::discover_for(&f.0, release).unwrap();
            assert!(catalog.hub_owned(), "{release:?}");
            let notices = report.notices();
            assert_eq!(
                notices.iter().any(|n| n.feature == "Optional maps"),
                noticed,
                "{release:?}: {notices:?}"
            );
        }
    }
    #[test]
    fn content_without_a_picker_hosts_and_joins_only_the_hub_map() {
        let f = tests::Fixture::new();
        fs::remove_dir(f.0.join("Maps/Multiplayer")).unwrap();
        fs::write(f.0.join("Maps/older.lua"), b"map").unwrap();
        assert!(Catalog::discover(&f.0).unwrap().hub_owned());
        assert_eq!(local_checksum(&f.0, NO_OVERLAY).unwrap(), Some(0));
        assert_eq!(transfer_source(&f.0, NO_OVERLAY).unwrap(), (vec![], false));
        for name in ["older.lua", "absent.lua", "../older.lua"] {
            assert!(local_checksum(&f.0, name).is_err(), "{name}");
            assert!(transfer_source(&f.0, name).is_err(), "{name}");
        }
        // A picker, even an empty one, is not hub-owned content.
        let f = tests::Fixture::new();
        assert!(!Catalog::discover(&f.0).unwrap().hub_owned());
        assert_eq!(local_checksum(&f.0, NO_OVERLAY).unwrap(), None);
    }
    #[test]
    #[ignore = "requires original scripts of versions 1.0, 1.2, 1.3 and 1.4"]
    fn every_version_launches_a_map_choice_the_setup_screen_offers() {
        for root in ["V10", "V12", "V13"] {
            let install = crate::fixtures::path(&format!("OLDER_CONTENT_{root}_ROOT"));
            let scripts = find(&install, "scripts").unwrap().unwrap();
            let catalog = Catalog::discover(&scripts).unwrap();
            assert!(catalog.hub_owned(), "{root}");
            assert!(catalog.names().is_empty(), "{root}");
            let map = catalog.resolve_launch(&scripts, NO_OVERLAY).unwrap();
            assert_eq!(map.identity, MapIdentity::LegacyEmpty, "{root}");
            assert_eq!(local_checksum(&scripts, NO_OVERLAY).unwrap(), Some(0));
        }
        let scripts = crate::fixtures::path("SCRIPTS");
        let catalog = Catalog::discover(&scripts).unwrap();
        assert!(!catalog.hub_owned());
        assert_eq!(catalog.names().len(), 25);
        let default = &catalog.names()[catalog.default_index().unwrap()];
        assert_eq!(default, NO_OVERLAY);
        let map = catalog.resolve_launch(&scripts, default).unwrap();
        assert_eq!(map.identity, MapIdentity::LegacyEmpty);
        assert_eq!(local_checksum(&scripts, default).unwrap(), Some(0));
    }
    #[test]
    fn older_content_missing_picker_and_missing_pair_are_local() {
        let f = tests::Fixture::new();
        fs::remove_dir(f.0.join("Maps/Multiplayer")).unwrap();
        fs::write(f.0.join("Maps/older.lua"), b"map").unwrap();
        let catalog = Catalog::discover(&f.0).unwrap();
        assert!(catalog.names().is_empty());
        assert!(
            catalog
                .resolve_launch(&f.0, "empty.lua")
                .unwrap()
                .bytes
                .is_empty()
        );
        assert!(catalog.resolve_launch(&f.0, "older.lua").is_err());
        assert!(catalog.resolve_launch(&f.0, "../older.lua").is_err());
    }
}

#[cfg(test)]
mod custom_maps_tests {
    use super::*;
    use crate::executable::release::Release;

    fn scripts_fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("Maps/Multiplayer")).unwrap();
        dir
    }

    fn add_builtin(root: &Path, name: &str, bytes: &[u8]) {
        fs::write(root.join("Maps/Multiplayer").join(name), bytes).unwrap();
        fs::write(root.join("Maps").join(name), bytes).unwrap();
    }

    #[test]
    fn missing_custom_folder_is_gracefully_ignored() {
        let scripts = scripts_fixture();
        add_builtin(scripts.path(), "empty.lua", b"");
        add_builtin(scripts.path(), "alpha.lua", b"-- builtin");
        let user_data = tempfile::tempdir().unwrap();
        let absent = custom_maps_dir(user_data.path());
        assert!(!absent.exists());

        let catalog =
            Catalog::discover_with_custom(scripts.path(), Release::V1_4, Some(absent.as_path()))
                .unwrap();
        assert_eq!(catalog.names(), ["alpha.lua", "empty.lua"]);
        assert_eq!(catalog.custom_names().count(), 0);
        assert!(!absent.exists(), "custom maps scan must stay read-only");
    }

    #[test]
    fn custom_maps_discover_sort_label_resolve_and_never_override_builtin() {
        let scripts = scripts_fixture();
        add_builtin(scripts.path(), "empty.lua", b"");
        add_builtin(scripts.path(), "harbor.lua", b"-- builtin harbor");

        let user_data = tempfile::tempdir().unwrap();
        let custom = custom_maps_dir(user_data.path());
        fs::create_dir(&custom).unwrap();
        // Built-in collisions (exact and ASCII case-variant) must never override.
        fs::write(custom.join("harbor.lua"), b"-- custom shadow").unwrap();
        fs::write(custom.join("EMPTY.LUA"), b"-- custom empty shadow").unwrap();
        // Valid custom maps in unsorted order.
        fs::write(custom.join("zeta.lua"), b"-- zeta custom").unwrap();
        fs::write(custom.join("Beta.lua"), b"-- beta custom").unwrap();
        fs::write(custom.join("alpine.lua"), b"-- alpine custom").unwrap();

        let catalog =
            Catalog::discover_with_custom(scripts.path(), Release::V1_4, Some(custom.as_path()))
                .unwrap();
        assert_eq!(
            catalog.names(),
            [
                "empty.lua",
                "harbor.lua",
                "alpine.lua",
                "Beta.lua",
                "zeta.lua",
            ]
        );
        assert_eq!(catalog.origin(0), Some(MapOrigin::BuiltIn));
        assert_eq!(catalog.origin(1), Some(MapOrigin::BuiltIn));
        assert_eq!(catalog.origin(2), Some(MapOrigin::Custom));
        assert_eq!(catalog.display_label(1).as_deref(), Some("harbor.lua"));
        assert_eq!(
            catalog.display_label(2).as_deref(),
            Some("[Custom] alpine.lua")
        );
        assert_eq!(
            catalog.display_label(3).as_deref(),
            Some("[Custom] Beta.lua")
        );
        assert!(!catalog.is_custom("harbor.lua"));
        assert!(catalog.is_custom("alpine.lua"));
        assert_eq!(catalog.default_index(), Some(0));

        // Built-in bytes stay intact; custom maps resolve their own bytes.
        let builtin = catalog
            .resolve_launch(scripts.path(), "harbor.lua")
            .unwrap();
        assert_eq!(builtin.bytes, b"-- builtin harbor");
        let custom_resolved = catalog.resolve_launch(scripts.path(), "Beta.lua").unwrap();
        assert_eq!(custom_resolved.bytes, b"-- beta custom");
        assert_eq!(
            custom_resolved.identity,
            MapIdentity::Named {
                basename: "Beta.lua".into(),
                checksum: b"-- beta custom"
                    .iter()
                    .fold(0u32, |s, b| s.wrapping_add(u32::from(*b))),
                source_len: b"-- beta custom".len() as u32,
            }
        );
    }

    #[test]
    fn custom_maps_skip_invalid_files_subdirectories_oversized_and_symlinks() {
        let scripts = scripts_fixture();
        add_builtin(scripts.path(), "empty.lua", b"");

        let user_data = tempfile::tempdir().unwrap();
        let custom = custom_maps_dir(user_data.path());
        fs::create_dir(&custom).unwrap();
        fs::write(custom.join("valid.lua"), b"-- ok").unwrap();
        fs::write(custom.join("readme.txt"), b"not lua").unwrap();
        fs::write(custom.join("intromap.lua"), b"excluded").unwrap();
        fs::write(custom.join("bad%.lua"), b"unsafe percent").unwrap();
        fs::write(custom.join(".hidden.lua"), b"leading dot").unwrap();
        fs::write(custom.join("CON.lua"), b"reserved").unwrap();
        fs::create_dir(custom.join("nested.lua")).unwrap();
        fs::write(custom.join("nested.lua/inside.lua"), b"never recursed").unwrap();
        let oversized = custom.join("huge.lua");
        fs::write(&oversized, b"").unwrap();
        File::options()
            .write(true)
            .open(&oversized)
            .unwrap()
            .set_len(u64::from(MAX_SOURCE_LEN) + 1)
            .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink(custom.join("valid.lua"), custom.join("linked.lua")).unwrap();
        }

        let catalog =
            Catalog::discover_with_custom(scripts.path(), Release::V1_4, Some(custom.as_path()))
                .unwrap();
        assert_eq!(catalog.names(), ["empty.lua", "valid.lua"]);
        assert_eq!(catalog.custom_names().collect::<Vec<_>>(), ["valid.lua"]);
    }

    #[test]
    fn custom_maps_deduplicate_case_collisions_and_preserve_mp_mismatch_detection() {
        let scripts = scripts_fixture();
        add_builtin(scripts.path(), "empty.lua", b"");

        let peer_a = tempfile::tempdir().unwrap();
        let custom_a = custom_maps_dir(peer_a.path());
        fs::create_dir(&custom_a).unwrap();
        fs::write(custom_a.join("Arena.lua"), b"-- peer a map").unwrap();
        fs::write(custom_a.join("arena.lua"), b"-- alt copy").unwrap();

        let catalog_a =
            Catalog::discover_with_custom(scripts.path(), Release::V1_4, Some(custom_a.as_path()))
                .unwrap();
        // On both case-sensitive and case-insensitive filesystems, only one entry appears.
        let arena_matches: Vec<_> = catalog_a
            .custom_names()
            .filter(|n| n.eq_ignore_ascii_case("arena.lua"))
            .collect();
        assert_eq!(arena_matches.len(), 1);
        let chosen = arena_matches[0];
        let sum_a = local_checksum_with_custom(scripts.path(), Some(custom_a.as_path()), chosen)
            .unwrap()
            .expect("peer A has the custom map");

        // Peer B without the custom map gets None from both standard and custom checksum checks.
        assert_eq!(local_checksum(scripts.path(), chosen).unwrap(), None);
        let peer_b = tempfile::tempdir().unwrap();
        assert_eq!(
            local_checksum_with_custom(
                scripts.path(),
                Some(custom_maps_dir(peer_b.path()).as_path()),
                chosen
            )
            .unwrap(),
            None
        );

        // Peer C with different contents for the same filename gets a different checksum.
        let peer_c = tempfile::tempdir().unwrap();
        let custom_c = custom_maps_dir(peer_c.path());
        fs::create_dir(&custom_c).unwrap();
        fs::write(custom_c.join(chosen), b"-- variant c").unwrap();
        let sum_c = local_checksum_with_custom(scripts.path(), Some(custom_c.as_path()), chosen)
            .unwrap()
            .expect("peer C has its own copy");
        assert_ne!(sum_a, sum_c);
    }
}
