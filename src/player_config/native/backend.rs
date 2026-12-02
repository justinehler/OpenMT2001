//! A data-only boundary for setup dialogs, also used by invented-data tests.
use rfd::{MessageButtons, MessageDialogResult, MessageLevel};
use std::path::{Path, PathBuf};

pub(super) trait Backend {
    fn message(&mut self, request: MessageDialog) -> MessageDialogResult;
    fn pick(&mut self, request: FileDialog, folder: bool) -> Option<PathBuf>;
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
    pub fn show(self, backend: &mut impl Backend) -> MessageDialogResult {
        backend.message(self)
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

pub(super) struct SystemBackend;
impl Backend for SystemBackend {
    fn message(&mut self, request: MessageDialog) -> MessageDialogResult {
        rfd::MessageDialog::new()
            .set_title(request.title)
            .set_description(request.description)
            .set_level(request.level)
            .set_buttons(request.buttons)
            .show()
    }
    fn pick(&mut self, request: FileDialog, folder: bool) -> Option<PathBuf> {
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

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::collections::VecDeque;
    #[derive(Default)]
    pub(in super::super) struct FakeBackend {
        pub replies: VecDeque<MessageDialogResult>,
        pub picks: VecDeque<Option<PathBuf>>,
        pub messages: Vec<MessageDialog>,
        pub pickers: Vec<(FileDialog, bool)>,
    }
    impl Backend for FakeBackend {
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
