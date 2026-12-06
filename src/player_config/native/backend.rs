//! A data-only boundary for setup dialogs, also used by invented-data tests.
use rfd::{MessageButtons, MessageDialogResult, MessageLevel};
use std::path::{Path, PathBuf};
#[cfg(any(target_os = "linux", test))]
mod linux;

pub(super) trait Backend {
    fn record_message_details(&mut self, _title: &str, _text: &str) -> Option<PathBuf> {
        None
    }
    fn open_folder(&mut self, _path: &Path) -> Result<(), String> {
        Err("Your desktop does not provide a folder opener".into())
    }
    /// Keeps the technical text behind a failure message in `setup.log`.
    fn log_detail(&mut self, _detail: &str) {}
    fn has_failure(&self) -> bool {
        false
    }
    fn working(
        &mut self,
        _message: &str,
    ) -> Option<crate::player_config::disc::progress::ProgressWindow> {
        None
    }
    /// Feedback for the optional search for an installed game. Unlike
    /// `working`, an unavailable window is no reason to ask the player anything.
    fn searching(
        &mut self,
        _message: &str,
    ) -> Option<crate::player_config::disc::progress::ProgressWindow> {
        None
    }
    fn message(&mut self, request: MessageDialog) -> MessageDialogResult;
    fn pick(&mut self, request: FileDialog, folder: bool) -> Option<PathBuf>;
    fn take_failure(&mut self) -> Option<String> {
        None
    }
}

pub(super) struct MessageDialog {
    pub title: String,
    pub description: String,
    pub level: MessageLevel,
    pub buttons: MessageButtons,
    /// Long text that a helper may show in a scrolling area, so its buttons
    /// stay on screen. It is not cut short.
    pub scrollable: bool,
}
impl MessageDialog {
    pub fn new() -> Self {
        Self {
            title: String::new(),
            description: String::new(),
            level: MessageLevel::Info,
            buttons: MessageButtons::Ok,
            scrollable: false,
        }
    }
    pub fn set_scrollable(mut self, scrollable: bool) -> Self {
        self.scrollable = scrollable;
        self
    }
    pub fn set_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }
    pub fn set_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }
    pub fn set_level(mut self, level: MessageLevel) -> Self {
        self.level = level;
        self
    }
    pub fn set_buttons(mut self, buttons: MessageButtons) -> Self {
        self.buttons = buttons;
        self
    }
    /// A question with several buttons that would need more than
    /// `MAX_SHORT_LINES` lines in a narrow dialog goes into a scrolling text
    /// area, where the buttons stay in reach however long the text is. (The
    /// helper's text area cannot hide its second button, so a one-button
    /// message is cut short instead.)
    pub(super) fn needs_scrolling(&self) -> bool {
        !self.scrollable
            && !matches!(self.buttons, MessageButtons::Ok)
            && wrapped_lines(&self.description, NARROW_COLUMNS) > MAX_SHORT_LINES
    }
    pub fn show(mut self, backend: &mut impl Backend) -> MessageDialogResult {
        // Only the Linux helpers can scroll; the other systems cut long text.
        if cfg!(target_os = "linux") && self.needs_scrolling() {
            self.scrollable = true;
        }
        if !self.scrollable {
            self.shorten_if_needed(backend);
        }
        if cfg!(windows) {
            self.explain_standard_buttons();
        }
        let buttons = self.buttons.clone();
        match (backend.message(self), buttons) {
            (MessageDialogResult::Yes, MessageButtons::YesNoCancelCustom(first, _, _)) => {
                MessageDialogResult::Custom(first)
            }
            (MessageDialogResult::No, MessageButtons::YesNoCancelCustom(_, second, _)) => {
                MessageDialogResult::Custom(second)
            }
            (reply, _) => reply,
        }
    }
    fn shorten_if_needed(&mut self, backend: &mut impl Backend) {
        let prefix = if cfg!(target_os = "linux") {
            shortened_narrow(&self.description)
        } else {
            shortened_description(&self.description)
        };
        if let Some(prefix) = prefix {
            let more = match backend.record_message_details(&self.title, &self.description) {
                Some(path) => format!(
                    "More details were saved to:\n{}",
                    crate::player_config::setup_report::compact_path(&path)
                ),
                None => "More details are in the terminal output.".into(),
            };
            self.description = format!("{prefix}\n\nThis message was shortened. {more}");
        }
    }
    pub(super) fn explain_standard_buttons(&mut self) {
        // rfd's MessageBoxW backend returns Yes/No and cannot rename buttons.
        if let MessageButtons::YesNoCancelCustom(first, second, cancel) = &self.buttons {
            self.description.push_str(&format!(
                "\n\nYes: {first}. No: {second}. Cancel: {cancel}."
            ));
        }
    }
}

/// Setup dialogs wrap near 28 columns on Linux and 14 lines is about 570 pixels,
/// which leaves room for a title bar and a panel on a 768 pixel screen.
pub(super) const NARROW_COLUMNS: usize = 28;
pub(super) const MAX_SHORT_LINES: usize = 14;
/// Lines a text takes when wrapped at `columns` characters.
pub(super) fn wrapped_lines(text: &str, columns: usize) -> usize {
    line_starts(text, columns).len()
}
/// Where each line of `text` starts (a byte offset) when it is wrapped at
/// `columns` the way the dialogs wrap it: words stay whole, only a word longer
/// than a line is split, and an empty line is a line.
fn line_starts(text: &str, columns: usize) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut offset = 0;
    for paragraph in text.split('\n') {
        starts.push(offset);
        let mut column = 0;
        for word in paragraph.split_whitespace() {
            let at = offset + word.as_ptr() as usize - paragraph.as_ptr() as usize;
            let length = word.chars().count();
            if column > 0 && column + 1 + length <= columns {
                column += 1 + length;
                continue;
            }
            if column > 0 {
                starts.push(at);
            }
            let mut remaining = length;
            let mut line = 1;
            while remaining > columns {
                if let Some((split, _)) = word.char_indices().nth(columns * line) {
                    starts.push(at + split);
                }
                line += 1;
                remaining -= columns;
            }
            column = remaining;
        }
        offset += paragraph.len() + 1;
    }
    starts
}
/// How a long message is cut: the wrap width, the line count above which it
/// is cut, and how many lines are kept (with or without its closing paragraph).
struct Cut {
    columns: usize,
    limit: usize,
    kept_with_ending: usize,
    ending_lines: usize,
    kept: usize,
}
/// A long message cut between words, never inside one; the final recovery
/// paragraph is kept after the cut when it is short.
fn cut(text: &str, how: &Cut) -> Option<String> {
    let starts = line_starts(text, how.columns);
    if starts.len() <= how.limit {
        return None;
    }
    let ending = text.rsplit("\n\n").next().unwrap_or("");
    if ending != text && line_starts(ending, how.columns).len() <= how.ending_lines {
        return Some(format!(
            "{}\n…\n{ending}",
            text[..starts[how.kept_with_ending]].trim_end()
        ));
    }
    Some(text[..starts[how.kept]].trim_end().to_owned())
}
/// Wide dialogs (Windows, macOS): 26 lines of 40 columns before the cut.
fn shortened_description(text: &str) -> Option<String> {
    cut(
        text,
        &Cut {
            columns: 40,
            limit: 26,
            kept_with_ending: 14,
            ending_lines: 5,
            kept: 20,
        },
    )
}
/// Linux helpers wrap near 28 columns: a one-button message (which cannot
/// scroll) is cut to about 14 lines, and a question with several buttons
/// scrolls instead (`MessageDialog::needs_scrolling`).
fn shortened_narrow(text: &str) -> Option<String> {
    cut(
        text,
        &Cut {
            columns: NARROW_COLUMNS,
            limit: MAX_SHORT_LINES,
            kept_with_ending: 4,
            ending_lines: 3,
            kept: 7,
        },
    )
}
/// Adds one entry to the setup log. The log is bounded: past 64 KiB it starts
/// over, so a long session cannot fill the disk.
fn append_log(path: &Path, detail: &str) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let old = std::fs::metadata(path).map_or(0, |metadata| metadata.len());
    let mut options = std::fs::OpenOptions::new();
    options.create(true);
    if old > 64 * 1024 {
        options.write(true).truncate(true);
    } else {
        options.append(true);
    }
    let text: String = detail.chars().take(4096).collect();
    writeln!(options.open(path)?, "{text}\n")
}
fn save_message_details(directory: &Path, title: &str, text: &str) -> std::io::Result<PathBuf> {
    let file = directory.join("setup-message.txt");
    let mut details = format!("{title}\n\n{text}");
    if details.chars().count() > 32_000 {
        details = details.chars().take(31_800).collect();
        details.push_str(
            "\n\nFurther details were omitted because this message exceeded the log limit.\n",
        );
    }
    crate::durable_write::write(&file, details.as_bytes())?;
    Ok(file)
}

pub(super) struct FileDialog {
    pub title: String,
    pub directory: Option<PathBuf>,
    pub filters: Vec<(String, Vec<String>)>,
}
impl FileDialog {
    pub fn new() -> Self {
        Self {
            title: String::new(),
            directory: None,
            filters: Vec::new(),
        }
    }
    pub fn set_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }
    pub fn set_directory(mut self, directory: impl AsRef<Path>) -> Self {
        self.directory = Some(directory.as_ref().into());
        self
    }
    pub fn add_filter(mut self, name: &str, extensions: &[&str]) -> Self {
        self.filters.push((
            name.into(),
            extensions.iter().map(|s| (*s).into()).collect(),
        ));
        self
    }
    pub fn pick_folder(self, backend: &mut impl Backend) -> Option<PathBuf> {
        backend.pick(self, true)
    }
    pub fn pick_file(self, backend: &mut impl Backend) -> Option<PathBuf> {
        backend.pick(self, false)
    }
}

#[derive(Default)]
pub(super) struct SystemBackend {
    failure: Option<String>,
}
impl Backend for SystemBackend {
    fn record_message_details(&mut self, title: &str, text: &str) -> Option<PathBuf> {
        let result = crate::player_config::disc::data_directory().and_then(|data| {
            let directory = data
                .parent()
                .ok_or("Cannot locate the setup message folder")?;
            save_message_details(directory, title, text).map_err(|error| error.to_string())
        });
        match result {
            Ok(file) => Some(file),
            Err(error) => {
                eprintln!("{title}: {text}\nCould not save message details: {error}");
                None
            }
        }
    }
    fn log_detail(&mut self, detail: &str) {
        let result = crate::player_config::disc::data_directory().and_then(|data| {
            let directory = data.parent().ok_or("Cannot locate the setup log folder")?;
            append_log(&directory.join("setup.log"), detail).map_err(|error| error.to_string())
        });
        if let Err(error) = result {
            eprintln!("Could not save setup log: {error}");
        }
    }
    fn open_folder(&mut self, path: &Path) -> Result<(), String> {
        if !path.is_dir() {
            return Err("This folder is not available yet".into());
        }
        let program = if cfg!(windows) {
            "explorer.exe"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        let mut child = std::process::Command::new(program)
            .arg(path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|error| error.to_string())?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
    fn has_failure(&self) -> bool {
        self.failure.is_some()
    }
    fn working(
        &mut self,
        message: &str,
    ) -> Option<crate::player_config::disc::progress::ProgressWindow> {
        eprintln!("{message}");
        match crate::player_config::disc::progress::ProgressWindow::open_titled(&format!(
            "{message} — Escape cancels setup"
        )) {
            Ok(window) => Some(window),
            Err(_) => {
                MessageDialog::new().set_title("OpenMT2001 is checking your files")
                    .set_description(format!("{message}. The status window is unavailable. Choose OK to continue and wait while setup checks the files. Large discs and network folders can take several minutes. Your original files stay unchanged."))
                    .set_buttons(MessageButtons::Ok).show(self);
                None
            }
        }
    }
    fn searching(
        &mut self,
        message: &str,
    ) -> Option<crate::player_config::disc::progress::ProgressWindow> {
        eprintln!("{message}");
        crate::player_config::disc::progress::ProgressWindow::open_titled(&format!(
            "{message} — Escape skips"
        ))
        .ok()
    }
    fn take_failure(&mut self) -> Option<String> {
        self.failure.take()
    }
    fn message(&mut self, request: MessageDialog) -> MessageDialogResult {
        #[cfg(target_os = "linux")]
        {
            // After a helper failure no other dialog can be shown either, and
            // the failure has been explained once: end the setup quietly.
            if self.failure.is_some() {
                return MessageDialogResult::Cancel;
            }
            let mut runtime = linux::SystemRuntime::default();
            let result = linux::message(&request, &mut runtime);
            if let Some(error) = runtime.failure {
                self.failure = Some(error);
            }
            result
        }
        #[cfg(not(target_os = "linux"))]
        {
            rfd::MessageDialog::new()
                .set_title(request.title)
                .set_description(request.description)
                .set_level(request.level)
                .set_buttons(request.buttons)
                .show()
        }
    }

    fn pick(&mut self, request: FileDialog, folder: bool) -> Option<PathBuf> {
        #[cfg(target_os = "linux")]
        {
            if self.failure.is_some() {
                return None;
            }
            let mut runtime = linux::SystemRuntime::default();
            let result = linux::pick(&request, folder, &mut runtime);
            if let Some(error) = runtime.failure {
                self.failure = Some(error);
            }
            result
        }
        #[cfg(not(target_os = "linux"))]
        {
            let mut dialog = rfd::FileDialog::new().set_title(request.title);
            if let Some(directory) = request.directory {
                dialog = dialog.set_directory(directory);
            }
            for (name, extensions) in request.filters {
                dialog = dialog.add_filter(name, &extensions);
            }
            if folder {
                dialog.pick_folder()
            } else {
                dialog.pick_file()
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::collections::VecDeque;
    #[derive(Default)]
    pub(in super::super) struct FakeBackend {
        pub recorded_details: Vec<(String, String)>,
        pub logged: Vec<String>,
        pub opened_folders: Vec<PathBuf>,
        pub failure: Option<String>,
        pub statuses: Vec<String>,
        pub replies: VecDeque<MessageDialogResult>,
        pub picks: VecDeque<Option<PathBuf>>,
        pub messages: Vec<MessageDialog>,
        pub pickers: Vec<(FileDialog, bool)>,
    }
    impl Backend for FakeBackend {
        fn record_message_details(&mut self, title: &str, text: &str) -> Option<PathBuf> {
            self.recorded_details.push((title.into(), text.into()));
            Some("engine/setup-message.txt".into())
        }
        fn log_detail(&mut self, detail: &str) {
            self.logged.push(detail.into());
        }
        fn open_folder(&mut self, path: &Path) -> Result<(), String> {
            self.opened_folders.push(path.into());
            Ok(())
        }
        fn has_failure(&self) -> bool {
            self.failure.is_some()
        }
        fn take_failure(&mut self) -> Option<String> {
            self.failure.take()
        }
        fn working(
            &mut self,
            message: &str,
        ) -> Option<crate::player_config::disc::progress::ProgressWindow> {
            self.statuses.push(message.into());
            None
        }
        fn message(&mut self, request: MessageDialog) -> MessageDialogResult {
            self.messages.push(request);
            self.replies.pop_front().expect("unexpected message")
        }
        fn pick(&mut self, request: FileDialog, folder: bool) -> Option<PathBuf> {
            self.pickers.push((request, folder));
            self.picks.pop_front().expect("unexpected picker")
        }
    }
    #[test]
    fn long_messages_keep_the_action_mapping_and_record_the_complete_body() {
        let original = format!(
            "Setup could not use this folder.\n{}\n\nChoose a different folder, or cancel setup.",
            "/invented-long-folder".repeat(2000)
        );
        let mut backend = FakeBackend {
            replies: [MessageDialogResult::No].into(),
            ..Default::default()
        };
        let result = MessageDialog::new()
            .set_title("Engine setup")
            .set_description(&original)
            .set_buttons(MessageButtons::YesNoCancelCustom(
                "Try again".into(),
                "Choose other files".into(),
                "Cancel setup".into(),
            ))
            .show(&mut backend);
        assert_eq!(
            result,
            MessageDialogResult::Custom("Choose other files".into())
        );
        let mut request = backend.messages.pop().unwrap();
        if cfg!(target_os = "linux") {
            // Linux scrolls long text instead of cutting it.
            assert!(request.scrollable);
            assert_eq!(request.description, original);
            assert!(backend.recorded_details.is_empty());
            return;
        }
        assert_eq!(backend.recorded_details[0].1, original);
        // Twenty lines of 40 characters when a single word is that long.
        assert_eq!(
            shortened_description(&"x".repeat(2000))
                .unwrap()
                .chars()
                .count(),
            800
        );
        assert!(request.description.contains("message was shortened"));
        assert!(
            request
                .description
                .contains("Choose a different folder, or cancel setup.")
        );
        assert!(request.description.contains("setup-message.txt"));
        if !cfg!(windows) {
            request.explain_standard_buttons();
        }
        assert!(request.description.contains("Yes: Try again"));
        let lines: usize = request
            .description
            .lines()
            .map(|line| line.chars().count().div_ceil(40).max(1))
            .sum();
        assert!(lines <= 30, "{lines} wrapped lines");
    }
    #[test]
    fn a_message_over_fourteen_narrow_lines_scrolls_and_a_short_one_does_not() {
        let question = || {
            MessageDialog::new().set_buttons(MessageButtons::YesNoCancelCustom(
                "A".into(),
                "B".into(),
                "C".into(),
            ))
        };
        let long = "word ".repeat(80);
        assert!(question().set_description(&long).needs_scrolling());
        assert!(
            !question()
                .set_description("Short question?")
                .needs_scrolling()
        );
        let edge = question().set_description(["abcdefghijklmnopqrstuvwxy"; 14].join(" "));
        assert_eq!(wrapped_lines(&edge.description, NARROW_COLUMNS), 14);
        assert!(!edge.needs_scrolling());
        let over = question().set_description(["abcdefghijklmnopqrstuvwxy"; 15].join(" "));
        assert!(over.needs_scrolling());
        assert_eq!(wrapped_lines("a\n\nb", 28), 3);
        // One button: no scrolling, the text is cut instead.
        let single = MessageDialog::new()
            .set_description(&long)
            .set_buttons(MessageButtons::Ok);
        assert!(!single.needs_scrolling());
    }
    #[test]
    fn a_long_message_is_cut_between_words_and_keeps_its_own_line_breaks() {
        let sentence = "OpenMT2001 could not open a setup window. On Ubuntu or Debian, install the dialog helper with: sudo apt install zenity";
        let text = format!(
            "{}\n\nFolder check: nothing found at '/invented/folder'.\n\nChoose another folder, or cancel setup.",
            [sentence; 12].join(" ")
        );
        let shown = shortened_description(&text).unwrap();
        assert!(shown.ends_with("\n…\nChoose another folder, or cancel setup."));
        let kept: Vec<&str> = shown.split_whitespace().collect();
        // Only whole words of the original: no word was cut in two.
        let original: std::collections::HashSet<&str> = text.split_whitespace().collect();
        assert!(
            kept.iter().all(|w| original.contains(w) || *w == "…"),
            "{shown}"
        );
        let starts = line_starts(&shown, 40);
        assert!(starts.len() <= 20, "{} lines", starts.len());
        assert!(shortened_description("short").is_none());
        assert!(shortened_description(&["word"; 26].join("\n")).is_none());
        assert!(shortened_description(&["word"; 27].join("\n")).is_some());
    }
    #[test]
    fn a_long_one_button_message_is_cut_to_fit_a_narrow_dialog_and_keeps_what_to_do_next() {
        let long = format!(
            "Something failed: {}\n\nChoose another folder and try again.",
            "a long account of what went wrong. ".repeat(40)
        );
        let cut = shortened_narrow(&long).expect("cut");
        assert!(cut.starts_with("Something failed:"));
        assert!(cut.ends_with("Choose another folder and try again."));
        assert!(wrapped_lines(&cut, NARROW_COLUMNS) <= 9, "{cut}");
        assert_eq!(shortened_narrow("A short message."), None);
        let mut backend = FakeBackend::default();
        let mut request = MessageDialog::new().set_description(&long);
        request.shorten_if_needed(&mut backend);
        if cfg!(target_os = "linux") {
            let lines = wrapped_lines(&request.description, NARROW_COLUMNS);
            assert!(lines <= 16, "{lines} lines:\n{}", request.description);
        }
        assert_eq!(wrapped_lines(&"x".repeat(60), 28), 3);
    }
    #[test]
    fn the_setup_log_collects_entries_and_starts_over_when_it_grows_large() {
        let temp = tempfile::tempdir().unwrap();
        let log = temp.path().join("engine/setup.log");
        append_log(&log, "first detail").unwrap();
        append_log(&log, "second detail").unwrap();
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(text.contains("first detail") && text.contains("second detail"));
        std::fs::write(&log, vec![b'x'; 70 * 1024]).unwrap();
        append_log(&log, "fresh detail").unwrap();
        assert_eq!(
            std::fs::read_to_string(&log).unwrap().trim(),
            "fresh detail"
        );
        append_log(&log, &"y".repeat(10_000)).unwrap();
        assert!(std::fs::metadata(&log).unwrap().len() < 6000);
    }
    #[test]
    fn message_logs_are_bounded_and_leave_other_files_unchanged() {
        let temp = tempfile::tempdir().unwrap();
        let keep = temp.path().join("keep.txt");
        std::fs::write(&keep, "proof-qv8-nx3").unwrap();
        let file = save_message_details(
            &temp.path().join("engine"),
            "Engine title",
            &"message-xq7 ".repeat(10_000),
        )
        .unwrap();
        assert!(std::fs::metadata(&file).unwrap().len() <= 32_000);
        let text = std::fs::read_to_string(file).unwrap();
        assert!(text.starts_with("Engine title"));
        assert!(text.contains("Further details were omitted"));
        assert_eq!(std::fs::read_to_string(keep).unwrap(), "proof-qv8-nx3");
    }
    #[test]
    fn fake_backend_records_message_and_picker_without_native_ui() {
        let mut backend = FakeBackend {
            replies: [MessageDialogResult::Ok].into(),
            picks: [Some("invented folder".into())].into(),
            ..Default::default()
        };
        assert_eq!(
            MessageDialog::new()
                .set_title("Engine title")
                .set_description("Engine message")
                .set_level(MessageLevel::Warning)
                .set_buttons(MessageButtons::OkCancel)
                .show(&mut backend),
            MessageDialogResult::Ok
        );
        assert_eq!(
            FileDialog::new()
                .set_title("Engine picker")
                .set_directory("invented root")
                .add_filter("Example", &["iso"])
                .pick_file(&mut backend),
            Some("invented folder".into())
        );
        assert_eq!(backend.messages[0].description, "Engine message");
        assert!(matches!(backend.messages[0].level, MessageLevel::Warning));
        assert_eq!(backend.pickers[0].0.filters[0].1, ["iso"]);
        assert!(!backend.pickers[0].1);
    }
}

#[cfg(test)]
mod windows_results {
    use super::super::{Console, Dialogs, Launch, NativeDialogs, PatchChoice};
    use super::{tests::FakeBackend, *};
    #[test]
    fn windows_generic_buttons_have_explicit_instructions() {
        let mut request = MessageDialog::new()
            .set_description("Choose files.")
            .set_buttons(MessageButtons::YesNoCancelCustom(
                "Folder".into(),
                "ISO".into(),
                "Quit".into(),
            ));
        request.explain_standard_buttons();
        assert_eq!(
            request.description,
            "Choose files.\n\nYes: Folder. No: ISO. Cancel: Quit."
        );
    }
    #[test]
    fn standard_windows_source_answers_open_the_matching_picker() {
        for (reply, folder) in [
            (MessageDialogResult::Yes, true),
            (MessageDialogResult::No, false),
        ] {
            let mut launch = Launch::new(
                false,
                false,
                Console::Windows {
                    attached_processes: 1,
                },
            );
            let mut ui = NativeDialogs {
                launch: &mut launch,
                selected_data: None,
                storage: None,
                backend: FakeBackend {
                    replies: [reply].into(),
                    picks: [Some("invented game".into())].into(),
                    ..Default::default()
                },
            };
            assert_eq!(ui.pick_folder(), Some("invented game".into()));
            assert_eq!(ui.backend.pickers[0].1, folder);
            assert!(ui.launch.picker_opened);
        }
    }
    #[test]
    fn standard_windows_patch_answers_choose_skip_or_cancel() {
        for reply in [
            MessageDialogResult::Yes,
            MessageDialogResult::No,
            MessageDialogResult::Cancel,
        ] {
            let mut launch = Launch::new(
                false,
                false,
                Console::Windows {
                    attached_processes: 1,
                },
            );
            let mut ui = NativeDialogs {
                launch: &mut launch,
                selected_data: None,
                storage: None,
                backend: FakeBackend {
                    replies: [reply.clone()].into(),
                    picks: [Some("invented patch.exe".into())].into(),
                    ..Default::default()
                },
            };
            let choice = ui.pick_patch("Invented installation");
            match reply {
                MessageDialogResult::Yes => assert!(matches!(choice, PatchChoice::File(_))),
                MessageDialogResult::No => assert!(matches!(choice, PatchChoice::Skip)),
                _ => assert!(matches!(choice, PatchChoice::Cancel)),
            }
        }
    }
}
