//! A data-only boundary for setup dialogs, also used by invented-data tests.
use rfd::{MessageButtons, MessageDialogResult, MessageLevel};
use std::path::{Path, PathBuf};
#[cfg(any(target_os = "linux", test))]
mod linux;

pub(super) trait Backend {
    fn open_folder(&mut self, _path: &Path) -> Result<(), String> {
        Err("Your desktop does not provide a folder opener".into())
    }
    fn has_failure(&self) -> bool {
        false
    }
    fn working(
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
}
impl MessageDialog {
    pub fn new() -> Self {
        Self {
            title: String::new(),
            description: String::new(),
            level: MessageLevel::Info,
            buttons: MessageButtons::Ok,
        }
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
    pub fn show(mut self, backend: &mut impl Backend) -> MessageDialogResult {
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
    pub(super) fn explain_standard_buttons(&mut self) {
        // rfd's MessageBoxW backend returns Yes/No and cannot rename buttons.
        if let MessageButtons::YesNoCancelCustom(first, second, cancel) = &self.buttons {
            self.description.push_str(&format!(
                "\n\nYes: {first}. No: {second}. Cancel: {cancel}."
            ));
        }
    }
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
            "{message} — close cancels after this check"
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
    fn take_failure(&mut self) -> Option<String> {
        self.failure.take()
    }
    fn message(&mut self, request: MessageDialog) -> MessageDialogResult {
        #[cfg(target_os = "linux")]
        {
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
        pub opened_folders: Vec<PathBuf>,
        pub failure: Option<String>,
        pub statuses: Vec<String>,
        pub replies: VecDeque<MessageDialogResult>,
        pub picks: VecDeque<Option<PathBuf>>,
        pub messages: Vec<MessageDialog>,
        pub pickers: Vec<(FileDialog, bool)>,
    }
    impl Backend for FakeBackend {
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
