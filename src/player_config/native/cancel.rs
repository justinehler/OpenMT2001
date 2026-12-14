//! A deliberate setup exit has an explanation; helper failure remains an error.
use super::{
    GamePaths, MessageButtons,
    backend::{Backend, MessageDialog},
};
/// How a step that stopped because the person cancelled ends: setup treats an
/// error that ends with this as a deliberate exit, with nothing saved.
pub(super) const EXTRACTION_CANCELLED: &str = "Extraction cancelled; configuration unchanged";
pub(super) fn complete(
    result: Result<Option<GamePaths>, String>,
    backend: &mut impl Backend,
) -> Result<Option<GamePaths>, String> {
    if let Some(error) = backend.take_failure() {
        return Err(error);
    }
    if result.as_ref().is_ok_and(Option::is_none) {
        MessageDialog::new().set_title("OpenMT2001 setup cancelled")
            .set_description("Setup closed without starting the game. Your original files were not changed. Open OpenMT2001 again when you are ready to finish setup.")
            .set_buttons(MessageButtons::Ok).show(backend);
        if let Some(error) = backend.take_failure() {
            return Err(error);
        }
    }
    result
}
#[cfg(test)]
mod tests {
    use super::super::{
        MessageDialogResult,
        backend::{FileDialog, tests::FakeBackend},
    };
    use super::*;
    #[test]
    fn cancellation_explains_the_exit_and_how_to_finish_setup() {
        let mut backend = FakeBackend {
            replies: [MessageDialogResult::Ok].into(),
            ..Default::default()
        };
        assert!(complete(Ok(None), &mut backend).unwrap().is_none());
        let message = &backend.messages[0];
        assert!(message.title.contains("cancelled"));
        assert!(message.description.contains("without starting the game"));
        assert!(message.description.contains("Open OpenMT2001 again"));
        assert!(backend.pickers.is_empty());
    }
    #[test]
    fn success_and_real_errors_do_not_show_a_cancellation_message() {
        let mut backend = FakeBackend::default();
        assert!(
            complete(Ok(Some(GamePaths::default())), &mut backend)
                .unwrap()
                .is_some()
        );
        assert_eq!(
            complete(Err("invented setup error".into()), &mut backend).unwrap_err(),
            "invented setup error"
        );
        assert!(backend.messages.is_empty());
    }
    #[test]
    fn helper_failure_is_not_reported_as_a_successful_user_cancellation() {
        struct Failed;
        impl Backend for Failed {
            fn message(&mut self, _: MessageDialog) -> MessageDialogResult {
                panic!("must preserve the helper error")
            }
            fn pick(&mut self, _: FileDialog, _: bool) -> Option<std::path::PathBuf> {
                panic!("unexpected picker")
            }
            fn take_failure(&mut self) -> Option<String> {
                Some("invented helper failure".into())
            }
        }
        assert_eq!(
            complete(Ok(None), &mut Failed).unwrap_err(),
            "invented helper failure"
        );
    }
    #[test]
    fn source_picker_cancel_returns_to_the_source_question() {
        use super::super::{Console, Dialogs, Launch, NativeDialogs};
        for reply in [MessageDialogResult::Yes, MessageDialogResult::No] {
            let mut launch = Launch::new(
                false,
                false,
                Console::Other {
                    stderr_is_terminal: false,
                },
            );
            let mut ui = NativeDialogs {
                launch: &mut launch,
                selected_data: None,
                storage: None,
                backend: FakeBackend {
                    replies: [reply, MessageDialogResult::Cancel].into(),
                    picks: [None].into(),
                    ..Default::default()
                },
            };
            assert!(ui.pick_folder().is_none());
            assert_eq!(ui.backend.messages.len(), 2);
            assert_eq!(ui.backend.pickers.len(), 1);
        }
    }
    #[test]
    fn patch_picker_cancel_returns_to_the_skip_or_choose_question() {
        use super::super::{Console, Dialogs, Launch, NativeDialogs, PatchChoice};
        let mut launch = Launch::new(
            false,
            false,
            Console::Other {
                stderr_is_terminal: false,
            },
        );
        let mut ui = NativeDialogs {
            launch: &mut launch,
            selected_data: None,
            storage: None,
            backend: FakeBackend {
                replies: [MessageDialogResult::Yes, MessageDialogResult::No].into(),
                picks: [None].into(),
                ..Default::default()
            },
        };
        assert!(matches!(
            ui.pick_patch("Invented installation"),
            PatchChoice::Skip
        ));
        assert_eq!(ui.backend.messages.len(), 2);
        assert_eq!(ui.backend.pickers.len(), 1);
    }
    #[test]
    fn picker_failure_is_preserved_instead_of_reopening_setup_forever() {
        use super::super::{Console, Dialogs, Launch, NativeDialogs};
        let mut launch = Launch::new(
            false,
            false,
            Console::Other {
                stderr_is_terminal: false,
            },
        );
        let mut ui = NativeDialogs {
            launch: &mut launch,
            selected_data: None,
            storage: None,
            backend: FakeBackend {
                failure: Some("invented picker failure".into()),
                replies: [MessageDialogResult::Yes].into(),
                picks: [None].into(),
                ..Default::default()
            },
        };
        assert!(ui.pick_folder().is_none());
        assert_eq!(
            complete(Ok(None), &mut ui.backend).unwrap_err(),
            "invented picker failure"
        );
        assert_eq!(ui.backend.messages.len(), 1);
    }
}
