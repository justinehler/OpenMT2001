//! Typed save refusals checked before the loader accepts a world.
use openmt2001::{
    engine_wording,
    game_data::front_end::{INCOMPATIBLE_SAVE_NOTICE, MISSING_LEVEL_NOTICE, Notice},
    level_catalog::Catalog,
    pe::PeImage,
    save::SaveFile,
};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    UnavailableLevel(u32),
    Incompatible,
    UnsupportedAuction,
    /// The save file itself cannot be read as a save (truncated, zeroed,
    /// trailing data, a bad header or extension). The text is for the log.
    Damaged(String),
    /// The save file could not be read from disk (permissions, a fault). The
    /// text is for the log.
    Unreadable(String),
    Storage(String),
}

impl Failure {
    pub(crate) fn context(self, context: &str) -> Self {
        match self {
            Self::Storage(error) => Self::Storage(format!("{context}: {error}")),
            other => other,
        }
    }
}

impl Failure {
    /// Shows paths under any of `roots` relative to it, the way the player
    /// knows their game folders.
    pub(crate) fn relative_to(self, roots: &[&std::path::Path]) -> Self {
        match self {
            Self::Storage(mut error) => {
                for root in roots {
                    let shown = root.display().to_string();
                    let shown = shown.trim_end_matches(['/', '\\']);
                    if shown.is_empty() {
                        continue;
                    }
                    // The loader joins names with `/` onto native paths and
                    // canonical paths on Windows carry a `\\?\` prefix, so
                    // one folder shows up in several spellings. The longest
                    // goes first, so a shorter one cannot leave a stub.
                    let mut spellings = Vec::new();
                    if cfg!(windows) {
                        spellings.push(format!(r"\\?\{shown}"));
                        spellings.push(format!(r"\\?\{}", shown.replace('/', "\\")));
                    }
                    spellings.push(shown.to_owned());
                    spellings.push(shown.replace('\\', "/"));
                    for spelling in spellings {
                        for separator in ["/", "\\"] {
                            error = error.replace(&format!("{spelling}{separator}"), "");
                        }
                    }
                }
                Self::Storage(error)
            }
            other => other,
        }
    }
}

impl From<String> for Failure {
    fn from(error: String) -> Self {
        Self::Storage(error)
    }
}
impl From<&str> for Failure {
    fn from(error: &str) -> Self {
        Self::Storage(error.into())
    }
}
impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnavailableLevel(id) => write!(f, "Saved level {id} is unavailable"),
            Self::Incompatible => f.write_str("Incompatible saved game"),
            Self::UnsupportedAuction => {
                f.write_str("Loading an original save made during an auction is not supported yet.")
            }
            Self::Damaged(error) | Self::Unreadable(error) | Self::Storage(error) => {
                f.write_str(error)
            }
        }
    }
}

/// `text` limited to what every language alphabet can draw, and to `limit`
/// characters.
fn plain(text: &str, limit: usize) -> String {
    let mut shown: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() || c == ' ' {
                c
            } else {
                '?'
            }
        })
        .take(limit + 1)
        .collect();
    if shown.chars().count() > limit {
        shown.truncate(limit.saturating_sub(3));
        shown.push_str("...");
    }
    shown
}

/// One line saying what went wrong, from the loader's detail text. A file
/// problem names the file as the detail does (relative to the game folder
/// when the loader could make it so); anything else gets a general line.
pub(crate) fn problem_line(detail: &str) -> String {
    // The text the system gives for "no such file" differs by platform; the
    // error number does not.
    let missing =
        detail.contains("(os error 2)") || (cfg!(windows) && detail.contains("(os error 3)"));
    let unreadable = detail.contains("(os error ");
    if !missing && !unreadable {
        return "The game could not set up this city.".into();
    }
    // `<operation>: <file>: <system reason> (os error N)`. A file name has no
    // ": " in it, so the file is the last part before the reason.
    let file = detail
        .rsplit_once(": ")
        .map(|(before, _)| before)
        .and_then(|before| before.rsplit(": ").next())
        .filter(|file| !file.is_empty());
    match (file, missing) {
        (Some(file), true) => format!("The game file {} is missing.", plain(&shorten(file), 120)),
        (Some(file), false) => format!(
            "The game file {} could not be read.",
            plain(&shorten(file), 120)
        ),
        (None, true) => "A game file is missing.".into(),
        (None, false) => "A game file could not be read.".into(),
    }
}
/// Keeps the end of a long path, which is the part that tells files apart.
fn shorten(file: &str) -> String {
    const LIMIT: usize = 44;
    let count = file.chars().count();
    if count <= LIMIT {
        return file.to_owned();
    }
    let tail: String = file.chars().skip(count - (LIMIT - 3)).collect();
    format!("...{tail}")
}

/// Checks the exact bytes the world loader will consume, before adoption.
pub(crate) fn validate<'a>(
    bytes: &'a [u8],
    compatibility: &[u8],
    catalog: &Catalog,
) -> Result<(SaveFile<'a>, usize, [u32; 4]), Failure> {
    let (save, metadata) = validate_save(bytes, compatibility)?;
    let index = catalog
        .find(metadata[0])
        .ok_or(Failure::UnavailableLevel(metadata[0]))?;
    Ok((save, index, metadata))
}

/// The part of `validate` that needs only the save and the executable's
/// compatibility record: the file reads as a save, was made by this game
/// version, and its engine records (when it has them) are whole.
pub(crate) fn validate_save<'a>(
    bytes: &'a [u8],
    compatibility: &[u8],
) -> Result<(SaveFile<'a>, [u32; 4]), Failure> {
    let damaged = Failure::Damaged;
    let save = SaveFile::parse(bytes).map_err(damaged)?;
    let header = save
        .sections
        .first()
        .ok_or_else(|| Failure::Damaged("save has no compatibility record".into()))?;
    if header.tag != 1 || header.payload != compatibility {
        return Err(Failure::Incompatible);
    }
    let metadata = save.level_metadata().map_err(Failure::Damaged)?;
    // The engine's own runtime records, when present, must be readable too.
    if let Some(extension) =
        openmt2001::save::extension::Extension::parse(&save).map_err(Failure::Damaged)?
    {
        extension
            .validate_runtime_section_set()
            .map_err(Failure::Damaged)?;
    }
    Ok((save, metadata))
}

/// A save without the session option section (0x400000) can only come from
/// the original 1.0, the one release whose writer has none. Played with the
/// files of a later release it is an older-version save: refuse it with the
/// "older version" notice rather than a failed city setup, which would send
/// the player to `--setup`. With 1.0 files it loads as a normal session.
pub(crate) fn check_session_options(
    save: &SaveFile<'_>,
    release: openmt2001::executable::release::Release,
) -> Result<(), Failure> {
    if release.writes_session_option_word() && !save.has_session_option_word() {
        return Err(Failure::Incompatible);
    }
    Ok(())
}

/// The executable's own notices; a version may not carry both. The engine's
/// wording stands in for an absent one.
#[derive(Default)]
pub(super) struct Messages {
    missing_level: Option<Notice>,
    incompatible: Option<Notice>,
}
impl Messages {
    pub(super) fn from_original(image: &PeImage<'_>) -> Result<Self, String> {
        // These are executable literals, not language resource IDs. 0x59b
        // is the incompatible notice's OK button (4bc290), not its body.
        let data = image.game_data()?;
        Ok(Self {
            missing_level: data.get(MISSING_LEVEL_NOTICE).ok().cloned(),
            incompatible: data.get(INCOMPATIBLE_SAVE_NOTICE).ok().cloned(),
        })
    }
    /// `save` is the name of the saved game the player chose.
    pub(super) fn prompt(&self, failure: &Failure, save: &str) -> Option<crate::prompt::Request> {
        let Notice { title, body } = match failure {
            // The validator at 48d990 formats one signed level identity.
            Failure::UnavailableLevel(_) => self
                .missing_level
                .clone()
                .unwrap_or_else(engine_wording::missing_level_notice),
            Failure::Incompatible => self
                .incompatible
                .clone()
                .unwrap_or_else(engine_wording::incompatible_save_notice),
            Failure::UnsupportedAuction => engine_wording::unsupported_auction_save_notice(),
            Failure::Damaged(_) => engine_wording::damaged_save_notice(&plain(save, 28)),
            Failure::Unreadable(detail) => engine_wording::unreadable_save_notice(
                &plain(save, 28),
                openmt2001::user_files::why(detail),
            ),
            Failure::Storage(detail) => {
                engine_wording::load_failed_notice(&plain(save, 28), &problem_line(detail))
            }
        };
        let body = if let Failure::UnavailableLevel(id) = failure {
            let mut body = body;
            if let Some(at) = body.windows(2).position(|bytes| bytes == b"%d") {
                body.splice(at..at + 2, (*id as i32).to_string().bytes());
            }
            body
        } else {
            body
        };
        // ScriptText consumes literal percent escapes after mapping the supplied
        // executable text to the active language's glyph row.
        let literal = |text: Vec<u8>| -> std::sync::Arc<[u8]> {
            let mut escaped = Vec::with_capacity(text.len());
            for byte in text {
                escaped.push(byte);
                if byte == b'%' {
                    escaped.push(byte);
                }
            }
            escaped.into()
        };
        let dialog = crate::human_dialog::Dialog {
            buttons: [0x59b, 0],
            button_count: 1,
            timeout: false,
            ..Default::default()
        };
        Some(crate::prompt::Request {
            script: Some(crate::prompt::ScriptText {
                title: Some(literal(title)),
                body: Some(literal(body)),
                format_value: 0,
                timeout: false,
            }),
            dialog: Some(dialog),
            title: 0,
            body: 0,
            dismissal_id: 0,
            card: None,
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn storage_context_names_load_operation_and_preserves_native_refusals() {
        use super::Failure;
        assert_eq!(
            Failure::from("zero divisor in finite x87 division")
                .context("Load Game sample.sav: prepare saved city")
                .to_string(),
            "Load Game sample.sav: prepare saved city: zero divisor in finite x87 division"
        );
        assert_eq!(
            Failure::Incompatible.context("Load Game"),
            Failure::Incompatible
        );
        assert_eq!(
            Failure::UnavailableLevel(7).context("Load Game"),
            Failure::UnavailableLevel(7)
        );
    }

    use super::super::{Entry, LevelTextCatalog, Load};
    use super::*;
    use std::{fs, path::PathBuf};

    fn catalog() -> Catalog {
        let mut catalog = Catalog::default();
        catalog
            .register(
                openmt2001::level_catalog::Registration {
                    id: 7,
                    directory: b"SYNTHETIC".to_vec(),
                    labels: openmt2001::level_catalog::Labels::Literal {
                        title: vec![],
                        description: vec![],
                    },
                    checksum: 0,
                },
                false,
                true,
            )
            .unwrap();
        catalog
    }
    fn save(id: u32, marker: u8) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&40u32.to_le_bytes());
        bytes.extend_from_slice(&[marker; 40]);
        for word in [0x2000u32, 16, id, 1950, 0, 1, u32::MAX, 0] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes
    }
    fn load(path: PathBuf) -> Load {
        Load {
            base: vec![],
            bounds: vec![[0.; 4]; 25],
            fonts: vec![],
            tab: vec![],
            list_fonts: vec![],
            list_tab: vec![],
            list_layout: openmt2001::frontend_list::Layout::new([20., 40., 284., 302.], 11., 3.)
                .unwrap(),
            info_layout: openmt2001::frontend_list::Layout::new([338., 287., 588., 379.], 12., 3.)
                .unwrap(),
            description_fonts: vec![],
            description_tab: vec![],
            slider_textures: vec![],
            title_fonts: vec![],
            title_tab: vec![],
            strings: vec![],
            level_text: LevelTextCatalog::default(),
            directories: vec![],
            app_root: PathBuf::new(),
            import_directory: PathBuf::new(),
            campaign_filename: None,
            profile_root: PathBuf::new(),
            entries: vec![Entry::read(path, String::new(), None, None)],
            chosen: Some(0),
            first: 0,
            description_first: 0,
            over_description: false,
            pointer_position: None,
            ui_tick: 0,
            visible: true,
            busy: false,
            request: None,
            notices: Vec::new(),
            message: None,
            delete_confirmation: None,
            refusal_messages: Messages {
                missing_level: Some(Notice {
                    title: b"Synthetic warning".to_vec(),
                    body: b"Synthetic missing level %d\nNo world accepted".to_vec(),
                }),
                incompatible: Some(Notice {
                    title: b"Synthetic incompatible title".to_vec(),
                    body: b"Synthetic incompatible body".to_vec(),
                }),
            },
            refusal_prompt: None,
            prompt_keys: Default::default(),
        }
    }

    #[test]
    fn load_refusal_kinds_and_dismissal_leave_the_panel_usable() {
        let scratch_root = openmt2001::fixtures::ScratchDirectory::new("LOAD_REFUSAL");
        let root = scratch_root.0.clone();
        fs::create_dir_all(&root).unwrap();
        let path = root.join("synthetic.sav");
        let catalog = catalog();
        for (bytes, expected) in [
            (save(987654, 1), Failure::UnavailableLevel(987654)),
            (save(7, 2), Failure::Incompatible),
        ] {
            fs::write(&path, bytes).unwrap();
            let mut load = load(path.clone());
            assert!(load.entries[0].metadata.is_ok());
            load.activate(0);
            assert_eq!(load.request.take(), Some(path.clone()));
            assert!(load.busy);
            let bytes = fs::read(&path).unwrap();
            let failure = validate(&bytes, &[1; 40], &catalog).unwrap_err();
            assert_eq!(failure, expected);
            load.refuse(failure);
            assert!(load.visible && !load.busy && load.request.is_none());
            assert!(load.message.is_none());
            assert_eq!(load.count(), 1);
            let request = load.prompt_request().unwrap();
            let dialog = request.dialog.unwrap();
            assert_eq!(
                (dialog.buttons, dialog.button_count, dialog.timeout),
                ([0x59b, 0], 1, false)
            );
            let script = request.script.unwrap();
            let (title, body) = match expected {
                Failure::UnavailableLevel(_) => (
                    b"Synthetic warning".as_slice(),
                    b"Synthetic missing level 987654\nNo world accepted".as_slice(),
                ),
                Failure::Incompatible => (
                    b"Synthetic incompatible title".as_slice(),
                    b"Synthetic incompatible body".as_slice(),
                ),
                _ => unreachable!(),
            };
            assert_eq!(script.title.as_deref(), Some(title));
            assert_eq!(script.body.as_deref(), Some(body));
            let row: Vec<_> = (0..=223).collect();
            let glyphs =
                crate::prompt::literal_glyphs(script.body.as_deref().unwrap(), &row).unwrap();
            let expected_glyphs = body
                .iter()
                .flat_map(|&byte| {
                    if byte == b'\n' {
                        vec![0x3c, 0x4e]
                    } else {
                        vec![byte - 32]
                    }
                })
                .collect::<Vec<_>>();
            assert_eq!(glyphs, expected_glyphs);
            load.activate(3); // The modal cannot select an underlying save.
            assert!(load.prompt_pending() && load.request.is_none());
            load.scroll(1);
            assert_eq!(load.first, 0);
            assert_eq!(load.hit([0.; 2]), None);
            load.activate(0); // OK
            assert!(load.visible && !load.prompt_pending());
            assert_eq!(load.chosen, Some(0));
            load.activate(0); // The same selected row can be loaded again.
            assert_eq!(load.request.take(), Some(path.clone()));
            load.refuse(expected);
            load.activate(0); // OK dismisses only the warning.
            assert!(load.visible && !load.prompt_pending() && !load.busy);
        }
        let mut truncated = save(7, 1);
        truncated.pop();
        // List information being readable must not relax full-load parsing.
        fs::write(&path, truncated).unwrap();
        let mut load = load(path.clone());
        assert!(
            load.entries[0].metadata.is_ok(),
            "metadata-only lists admit this row"
        );
        load.activate(0);
        load.request.take();
        let bytes = fs::read(&path).unwrap();
        let failure = validate(&bytes, &[1; 40], &catalog).unwrap_err();
        assert!(matches!(failure, Failure::Damaged(_)));
        load.refuse(failure);
        // A damaged save is shown to the player too, not only logged.
        assert!(load.visible && !load.busy && load.prompt_pending());
        assert!(
            load.message
                .as_ref()
                .is_some_and(|message| message.contains("truncated"))
        );
        assert!(load.request.is_none());
        load.activate(0); // OK
        assert!(load.visible && !load.prompt_pending());
        assert!(validate(&save(7, 1), &[1; 40], &catalog).is_ok());
        fs::remove_dir_all(root).unwrap();
    }

    /// A save without the session option section is a 1.0 save. With 1.0's own
    /// files it loads; with later files the player gets the older-version
    /// notice, not a failed city setup that points at `--setup`.
    #[test]
    fn a_save_without_the_option_section_is_an_older_version_save_for_later_releases() {
        use openmt2001::executable::release::Release;
        let bytes = save(7, 1);
        // Native 1.4 saves end with the option section; 1.0 saves do not.
        let with = {
            let terminator = bytes.len() - 8;
            let mut with = bytes[..terminator].to_vec();
            for word in [0x400000u32, 4, 0, u32::MAX, 0] {
                with.extend_from_slice(&word.to_le_bytes());
            }
            with
        };
        let (save_without, ..) = validate(&bytes, &[1; 40], &catalog()).unwrap();
        let (save_with, ..) = validate(&with, &[1; 40], &catalog()).unwrap();
        for release in [
            Release::V1_2,
            Release::V1_3,
            Release::V1_4,
            Release::Unrecognized,
        ] {
            assert_eq!(
                check_session_options(&save_without, release),
                Err(Failure::Incompatible),
                "{release:?}"
            );
            assert_eq!(check_session_options(&save_with, release), Ok(()));
        }
        assert_eq!(check_session_options(&save_without, Release::V1_0), Ok(()));
        assert_eq!(check_session_options(&save_with, Release::V1_0), Ok(()));
        // The window says so in the version notice, and never mentions --setup.
        let mut load = load(PathBuf::new());
        load.refusal_messages = Messages::default();
        load.refuse(Failure::Incompatible);
        let (title, body) = notice_text(&load);
        assert_eq!(title, "Save too old");
        assert!(!body.contains("--setup"), "{body}");
    }

    fn notice_text(load: &Load) -> (String, String) {
        let script = load.prompt_request().unwrap().script.unwrap();
        let text = |bytes: Option<std::sync::Arc<[u8]>>| {
            String::from_utf8(bytes.unwrap().to_vec()).unwrap()
        };
        (text(script.title), text(script.body))
    }

    /// Every way a save file can be damaged: chosen in the list, it gets a
    /// notice in the window that names the save and says the file is
    /// damaged, the list stays, and the file is not touched.
    #[test]
    fn a_damaged_save_is_explained_in_the_window_and_left_alone() {
        let catalog = catalog();
        let good = save(7, 1);
        let mut cases: Vec<(String, Vec<u8>)> = vec![
            ("empty".into(), Vec::new()),
            ("zeros".into(), vec![0; good.len()]),
            ("one zero".into(), vec![0]),
            ("trailing data".into(), [good.clone(), vec![9; 7]].concat()),
            (
                "garbage".into(),
                (0..300u32).map(|n| (n * 31 % 251) as u8).collect(),
            ),
            ("bad header word".into(), {
                let mut bytes = good.clone();
                bytes[0] = 0x7f;
                bytes
            }),
        ];
        for cut in [1, 4, 7, 8, 20, 47, good.len() - 1] {
            cases.push((format!("cut at {cut}"), good[..cut].to_vec()));
        }
        for (what, bytes) in cases {
            let root = openmt2001::fixtures::unique_scratch("LOAD_DAMAGED_SAVE");
            let path = root.join("ab.sav");
            fs::write(&path, &bytes).unwrap();
            let mut load = load(path.clone());
            load.chosen = Some(0);
            load.request = Some(path.clone());
            let failure = validate(&bytes, &[1; 40], &catalog).unwrap_err();
            assert!(
                matches!(failure, Failure::Damaged(_) | Failure::Incompatible),
                "{what}: {failure:?}"
            );
            if matches!(failure, Failure::Incompatible) {
                continue; // that has its own original notice
            }
            load.refuse(failure);
            assert!(
                load.visible && !load.busy && load.prompt_pending(),
                "{what}"
            );
            let (title, body) = notice_text(&load);
            assert_eq!(title, "Load failed", "{what}");
            assert!(body.contains("ab"), "{what}: {body}");
            assert!(body.contains("damaged or incomplete"), "{what}: {body}");
            assert!(body.contains("left as it was"), "{what}: {body}");
            assert!(!body.contains("--setup"), "{what}: {body}");
            assert!(body.is_ascii(), "{what}");
            // The player answers it and is back on the same list.
            load.activate(0);
            assert!(load.visible && !load.prompt_pending() && load.chosen == Some(0));
            assert_eq!(fs::read(&path).unwrap(), bytes, "{what}: file untouched");
            let _ = fs::remove_dir_all(root);
        }
        assert!(validate(&good, &[1; 40], &catalog).is_ok());
    }

    /// The case #1460 reports: a save whose header cannot even be listed, chosen
    /// in the list and answered with Ok, used to do nothing visible.
    #[test]
    fn ok_on_a_save_the_list_could_not_read_shows_the_notice() {
        let root = openmt2001::fixtures::unique_scratch("LOAD_LIST_DAMAGED");
        for (what, bytes) in [
            ("empty", Vec::new()),
            ("zeros", vec![0u8; 200]),
            ("short", vec![1u8, 0, 0, 0, 9, 9]),
        ] {
            let path = root.join("zz.sav");
            fs::write(&path, &bytes).unwrap();
            let mut load = load(path.clone());
            assert!(load.entries[0].metadata.is_err(), "{what}");
            load.chosen = Some(0);
            load.activate(0); // Ok
            assert!(
                load.visible && !load.busy && load.prompt_pending(),
                "{what}"
            );
            assert!(load.request.is_none(), "{what}: nothing is started");
            let (_, body) = notice_text(&load);
            assert!(
                body.contains("zz") && body.contains("damaged or incomplete"),
                "{what}: {body}"
            );
            load.activate(0); // dismiss
            assert!(load.visible && !load.prompt_pending() && load.chosen == Some(0));
            assert_eq!(fs::read(&path).unwrap(), bytes, "{what}: untouched");
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_save_the_disk_will_not_give_is_a_notice_that_says_why() {
        for (detail, why) in [
            ("a.sav: Permission denied (os error 13)", "permission"),
            ("a.sav: Input/output error (os error 5)", "disk reported"),
        ] {
            let mut load = load(PathBuf::from("ab.sav"));
            load.chosen = Some(0);
            load.request = Some(PathBuf::from("ab.sav"));
            load.refuse(Failure::Unreadable(detail.into()));
            assert!(load.visible && !load.busy && load.prompt_pending());
            let (title, body) = notice_text(&load);
            assert_eq!(title, "Load failed");
            assert!(body.contains("ab") && body.contains(why), "{body}");
            assert!(body.contains("left as it was"), "{body}");
            load.activate(0);
            assert!(load.visible && !load.prompt_pending() && load.chosen == Some(0));
        }
    }

    /// The Load list when the saves folder cannot be opened: a notice that
    /// names the folder, an empty list, no exit, and a good folder beside a
    /// bad entry still lists its saves.
    #[cfg(unix)]
    #[test]
    fn a_saves_folder_that_cannot_be_opened_is_named_and_the_screen_stays_usable() {
        use std::os::unix::fs::PermissionsExt;
        let root = openmt2001::fixtures::unique_scratch("LOAD_FOLDER_DENIED");
        let locked = root.join("locked");
        let open = root.join("open");
        fs::create_dir_all(&locked).unwrap();
        fs::create_dir_all(&open).unwrap();
        fs::write(open.join("good.sav"), save(7, 1)).unwrap();
        // A saved game that is an alias to nowhere does not hide the others.
        std::os::unix::fs::symlink(root.join("nowhere.sav"), open.join("dangling.sav")).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o0)).unwrap();
        let denied = fs::read_dir(&locked).is_err();
        let mut load = load(PathBuf::from("x.sav"));
        load.entries.clear();
        load.directories = vec![locked.clone(), open.clone()];
        load.profile_root = root.join("profile");
        load.app_root = root.clone();
        load.open();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(load.visible, "the Load screen stays up");
        assert!(
            load.entries.iter().any(|entry| entry.name == "good"),
            "the readable folder is still listed"
        );
        if denied {
            assert_eq!(load.notices.len(), 1, "{:?}", load.notices);
            let notice = &load.notices[0];
            assert!(notice.contains("locked"), "{notice}");
            assert!(notice.contains("permission"), "{notice}");
            assert!(notice.contains("Nothing was changed"), "{notice}");
            assert!(notice.is_ascii() && notice.len() < 400, "{notice}");
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_missing_game_file_is_named_in_the_notice_the_player_sees() {
        let mut load = load(PathBuf::from("synthetic.sav"));
        load.chosen = Some(0);
        load.request = Some(PathBuf::from("profiles/ab.sav"));
        let missing = std::path::Path::new("parameters/parameter.prm");
        // The operating system's own "not found" error, as a real read gives.
        let io = std::io::Error::from_raw_os_error(2);
        let failure = Failure::from(format!(
            "Load Game profiles/ab.sav: prepare saved city: {}",
            openmt2001::stall::name_file(missing, io)
        ));
        load.refuse(failure);
        assert!(load.prompt_pending() && !load.busy && load.request.is_none());
        let (title, body) = notice_text(&load);
        assert_eq!(title, "Load failed");
        assert!(body.contains("The saved game ab did not open."), "{body}");
        assert!(
            body.contains("The game file parameters/parameter.prm is missing."),
            "{body}"
        );
        assert!(body.contains("left as it was"), "{body}");
        assert!(body.contains("--setup"), "{body}");
        // The log keeps the whole detail.
        assert!(
            load.message
                .as_deref()
                .is_some_and(|message| message.contains("parameters/parameter.prm"))
        );
        // OK closes the notice and the same save can be tried again.
        load.activate(0);
        assert!(!load.prompt_pending() && load.chosen == Some(0));
    }

    #[test]
    fn problem_lines_say_what_failed_in_one_sentence() {
        let missing = openmt2001::stall::name_file(
            std::path::Path::new("scripts/DEFAULT/ai.lua"),
            std::io::Error::from_raw_os_error(2),
        );
        assert_eq!(
            problem_line(&format!("Load Game a.sav: prepare saved city: {missing}")),
            "The game file scripts/DEFAULT/ai.lua is missing."
        );
        let denied = openmt2001::stall::name_file(
            std::path::Path::new("Standard/route_smalltable.bin"),
            std::io::Error::from_raw_os_error(13),
        );
        assert_eq!(
            problem_line(&format!("prepare saved city: road route table: {denied}")),
            "The game file Standard/route_smalltable.bin could not be read."
        );
        assert_eq!(
            problem_line("saved difficulty differs from selected level input"),
            "The game could not set up this city."
        );
        // A long path keeps its end, and odd characters are not drawn.
        let long = format!("{}/file\u{e9}.lua", "folder".repeat(20));
        let line = problem_line(&format!("x: {long}: gone (os error 2)"));
        assert!(line.starts_with("The game file ..."), "{line}");
        assert!(line.contains("folder/file?.lua is missing."), "{line}");
        assert!(line.len() < 80, "{line}");
    }

    #[test]
    fn game_folders_are_shown_relative_to_themselves() {
        use std::path::Path;
        // Built with the platform's separator, as the loader's paths are.
        let root = Path::new("games").join("mt");
        let other = Path::new("data").join("Essential");
        let timetable = root.join("parameters").join("timetable.prm");
        let script = other.join("scripts").join("a.lua");
        let failure = Failure::from(format!(
            "Load Game p/ab.sav: prepare saved city: {}: gone (os error 2); {}",
            timetable.display(),
            script.display()
        ))
        .relative_to(&[&root, &other]);
        assert_eq!(
            failure.to_string(),
            format!(
                "Load Game p/ab.sav: prepare saved city: {}: gone (os error 2); {}",
                Path::new("parameters").join("timetable.prm").display(),
                Path::new("scripts").join("a.lua").display()
            )
        );
        // Names joined with `/` onto a native folder, as `content_join` does.
        let mixed = Failure::from(format!("{}/parameters/x.prm: gone", root.display()))
            .relative_to(&[&root]);
        assert_eq!(mixed.to_string(), "parameters/x.prm: gone");
        // A folder that is not a prefix is left alone.
        let elsewhere = Failure::from(format!("{}: gone", other.display())).relative_to(&[&root]);
        assert_eq!(elsewhere.to_string(), format!("{}: gone", other.display()));
        assert_eq!(
            Failure::Incompatible.relative_to(&[&root]),
            Failure::Incompatible
        );
    }

    #[test]
    fn a_version_without_the_notices_refuses_in_the_engines_words() {
        for (failure, notice) in [
            (
                Failure::UnavailableLevel(7),
                engine_wording::missing_level_notice(),
            ),
            (
                Failure::Incompatible,
                engine_wording::incompatible_save_notice(),
            ),
        ] {
            let mut load = load(PathBuf::from("synthetic.sav"));
            load.refusal_messages = Messages::default();
            load.refuse(failure);
            assert!(!load.busy && load.prompt_pending());
            let script = load.prompt_request().unwrap().script.unwrap();
            assert_eq!(script.title.as_deref(), Some(notice.title.as_slice()));
            let body = String::from_utf8(notice.body).unwrap().replace("%d", "7");
            assert_eq!(script.body.as_deref(), Some(body.as_bytes()));
        }
    }

    #[test]
    #[ignore = "requires supplied original v1.4 executable"]
    fn original_refusal_fields_use_executable_literals_and_localized_ok() {
        let bytes = fs::read(openmt2001::fixtures::path("EXE")).unwrap();
        let image = PeImage::parse(&bytes).unwrap();
        let messages = Messages::from_original(&image).unwrap();
        let original_text = |address: u32| -> Vec<u8> {
            (0..)
                .map(|offset| image.at(address + offset, 1).unwrap()[0])
                .take_while(|&byte| byte != 0)
                .collect()
        };
        for (failure, title_address, body_address) in [
            (Failure::UnavailableLevel(987654), 0x55a0c0, 0x541e54),
            (Failure::Incompatible, 0x545ed8, 0x545e7c),
        ] {
            let request = messages.prompt(&failure, "synthetic").unwrap();
            let script = request.script.unwrap();
            let title = original_text(title_address);
            let body = original_text(body_address);
            let body = if matches!(failure, Failure::UnavailableLevel(_)) {
                String::from_utf8(body)
                    .unwrap()
                    .replacen("%d", "987654", 1)
                    .into_bytes()
            } else {
                body
            };
            assert_eq!(script.title.as_deref(), Some(title.as_slice()));
            assert_eq!(script.body.as_deref(), Some(body.as_slice()));
            assert_eq!(request.dialog.unwrap().buttons[0], 0x59b);
        }
    }
}

#[cfg(test)]
mod interim_auction_tests {
    use super::*;

    #[test]
    fn unsupported_auction_uses_engine_worded_visible_prompt() {
        let request = Messages::default()
            .prompt(&Failure::UnsupportedAuction, "synthetic")
            .unwrap();
        let text = request.script.unwrap();
        let wording = engine_wording::unsupported_auction_save_notice();
        assert_eq!(text.title.unwrap().as_ref(), wording.title);
        assert_eq!(text.body.unwrap().as_ref(), wording.body);
        assert_eq!(request.dialog.unwrap().button_count, 1);
        assert_eq!(
            Failure::UnsupportedAuction.context("load"),
            Failure::UnsupportedAuction
        );
    }
}
