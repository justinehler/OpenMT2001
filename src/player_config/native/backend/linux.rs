//! Linux setup messages keep helper failure distinct from user cancellation.
use super::{MessageButtons, MessageDialog, MessageDialogResult};
use std::{ffi::OsString, path::Path};

pub(super) struct Reply {
    pub code: Option<i32>,
    pub output: String,
    pub error: String,
}
pub(super) trait Runtime {
    fn run(&mut self, program: &str, args: &[OsString]) -> Result<Reply, String>;
    fn read_line(&mut self, prompt: &str) -> Result<Option<String>, String>;
    fn report(&mut self, message: &str);
}

#[cfg(target_os = "linux")]
#[derive(Default)]
pub(super) struct SystemRuntime {
    pub failure: Option<String>,
}
#[cfg(target_os = "linux")]
impl Runtime for SystemRuntime {
    fn run(&mut self, program: &str, args: &[OsString]) -> Result<Reply, String> {
        let output = std::process::Command::new(program)
            .args(args)
            .output()
            .map_err(|e| e.to_string())?;
        Ok(Reply {
            code: output.status.code(),
            output: String::from_utf8(output.stdout).map_err(|e| e.to_string())?,
            error: String::from_utf8_lossy(&output.stderr).into(),
        })
    }
    fn read_line(&mut self, prompt: &str) -> Result<Option<String>, String> {
        use std::io::{IsTerminal, Write};
        if !std::io::stdin().is_terminal() || !std::io::stderr().is_terminal() {
            return Err("No terminal is open for setup".into());
        }
        eprint!("{prompt}");
        std::io::stderr().flush().map_err(|e| e.to_string())?;
        let mut line = String::new();
        if std::io::stdin()
            .read_line(&mut line)
            .map_err(|e| e.to_string())?
            == 0
        {
            return Ok(None);
        }
        Ok(Some(line.trim_end_matches(['\r', '\n']).into()))
    }
    fn report(&mut self, message: &str) {
        self.failure = Some(message.into());
        eprintln!("{message}");
        match super::super::super::disc::data_directory().and_then(|data| {
            let path = data
                .parent()
                .ok_or("Cannot locate setup log folder")?
                .join("setup.log");
            write_log(&path, message).map_err(|e| e.to_string())?;
            Ok(path)
        }) {
            Ok(path) => eprintln!("Setup help was saved to '{}'", path.display()),
            Err(error) => eprintln!("Could not save setup help: {error}"),
        }
    }
}
fn write_log(path: &Path, message: &str) -> std::io::Result<()> {
    let text: String = message.chars().take(4096).collect();
    crate::durable_write::write(path, text.as_bytes())
}
const HELP: &str = "OpenMT2001 could not open a setup window. On Ubuntu or Debian, install the dialog helper with: sudo apt install zenity\nThen open OpenMT2001 again. From the extracted engine folder, you can also select your files from a terminal: ./openmt2001 --setup --source \"/path/to/your/game-folder-or-disc.iso\"";
fn unavailable(runtime: &mut impl Runtime, context: &str, errors: &[String]) {
    runtime.report(&format!(
        "{HELP}\n\n{context}\n\nDetails: {}",
        errors.join("; ")
    ));
}
fn choices(buttons: &MessageButtons) -> Vec<(String, MessageDialogResult)> {
    use MessageDialogResult as R;
    match buttons {
        MessageButtons::YesNoCancelCustom(a, b, c) => vec![
            (a.clone(), R::Custom(a.clone())),
            (b.clone(), R::Custom(b.clone())),
            (c.clone(), R::Cancel),
        ],
        MessageButtons::OkCancel => vec![("OK".into(), R::Ok), ("Cancel".into(), R::Cancel)],
        MessageButtons::Ok => vec![("OK".into(), R::Ok)],
        // The engine owns its request vocabulary; reject additions visibly.
        _ => vec![],
    }
}
fn args(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}
fn zenity_message(
    request: &MessageDialog,
    runtime: &mut impl Runtime,
) -> Result<MessageDialogResult, String> {
    let options = choices(&request.buttons);
    let Some((first, result)) = options.first() else {
        return Err("Unsupported setup question".into());
    };
    let mut command = args(&[
        "--no-markup",
        "--title",
        &request.title,
        "--text",
        &request.description,
        "--ok-label",
        first,
    ]);
    if options.len() == 1 {
        command.push(
            match request.level {
                super::MessageLevel::Error => "--error",
                super::MessageLevel::Warning => "--warning",
                _ => "--info",
            }
            .into(),
        );
    } else {
        command.extend(args(&[
            "--question",
            "--cancel-label",
            &options.last().unwrap().0,
        ]));
        if options.len() == 3 {
            command.extend(args(&["--extra-button", &options[1].0]));
        }
    }
    let reply = runtime.run("zenity", &command)?;
    let output = reply.output.trim_end_matches(['\r', '\n']);
    if options.len() == 3 && output == options[1].0 && matches!(reply.code, Some(0 | 1)) {
        return Ok(options[1].1.clone());
    }
    match reply.code {
        Some(0) if output.is_empty() => Ok(result.clone()),
        Some(1) if output.is_empty() && reply.error.trim().is_empty() => {
            Ok(MessageDialogResult::Cancel)
        }
        _ => Err(format!(
            "zenity failed (status {:?}): {}",
            reply.code,
            reply.error.trim()
        )),
    }
}
fn kdialog_message(
    request: &MessageDialog,
    runtime: &mut impl Runtime,
) -> Result<MessageDialogResult, String> {
    let options = choices(&request.buttons);
    if options.is_empty() {
        return Err("Unsupported setup question".into());
    }
    let mut command = args(&["--title", &request.title]);
    let text = plain_kdialog_text(&request.description);
    match options.len() {
        3 => command.extend(args(&[
            "--yesnocancel",
            &text,
            "--yes-label",
            &options[0].0,
            "--no-label",
            &options[1].0,
            "--cancel-label",
            &options[2].0,
        ])),
        2 => command.extend(args(&[
            "--yesno",
            &text,
            "--yes-label",
            &options[0].0,
            "--no-label",
            &options[1].0,
        ])),
        _ => command.extend(args(&[
            match request.level {
                super::MessageLevel::Error => "--error",
                super::MessageLevel::Warning => "--sorry",
                _ => "--msgbox",
            },
            &text,
        ])),
    }
    let reply = runtime.run("kdialog", &command)?;
    match reply.code {
        Some(0) => Ok(options[0].1.clone()),
        Some(1) if reply.error.trim().is_empty() && options.len() > 1 => Ok(options[1].1.clone()),
        Some(2) if reply.error.trim().is_empty() && options.len() == 3 => {
            Ok(MessageDialogResult::Cancel)
        }
        _ => Err(format!(
            "kdialog failed (status {:?}): {}",
            reply.code,
            reply.error.trim()
        )),
    }
}
fn plain_kdialog_text(text: &str) -> String {
    format!(
        "<qt>{}</qt>",
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('\n', "<br/>")
    )
}
pub(super) fn message(request: &MessageDialog, runtime: &mut impl Runtime) -> MessageDialogResult {
    let mut errors = Vec::new();
    match zenity_message(request, runtime) {
        Ok(reply) => return reply,
        Err(error) => errors.push(error),
    }
    match kdialog_message(request, runtime) {
        Ok(reply) => return reply,
        Err(error) => errors.push(error),
    }
    let options = choices(&request.buttons);
    let mut prompt = format!("{}\n{}\n", request.title, request.description);
    for (index, (label, _)) in options.iter().enumerate() {
        prompt.push_str(&format!("{}: {label}\n", index + 1));
    }
    prompt.push_str("Enter a number, or press Enter to close setup: ");
    loop {
        match runtime.read_line(&prompt) {
            Ok(Some(line)) if !line.trim().is_empty() => {
                if let Some(reply) = line
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| n.checked_sub(1))
                    .and_then(|n| options.get(n))
                {
                    return reply.1.clone();
                }
                prompt = "That choice was not listed. Enter one of the numbers above, or press Enter to close setup: ".into();
            }
            Ok(_) => return MessageDialogResult::Cancel,
            Err(error) => {
                errors.push(error);
                unavailable(
                    runtime,
                    &format!("{}: {}", request.title, request.description),
                    &errors,
                );
                return MessageDialogResult::Cancel;
            }
        }
    }
}

fn zenity_pick(
    request: &super::FileDialog,
    folder: bool,
    runtime: &mut impl Runtime,
) -> Result<Option<std::path::PathBuf>, String> {
    let mut command = args(&["--file-selection", "--title", &request.title]);
    if folder {
        command.push("--directory".into());
    }
    if let Some(directory) = &request.directory {
        command.push("--filename".into());
        let mut initial = directory.as_os_str().to_owned();
        initial.push(std::path::MAIN_SEPARATOR_STR);
        command.push(initial);
    }
    for (name, extensions) in &request.filters {
        command.extend(args(&[
            "--file-filter",
            &format!(
                "{name} | {}",
                extensions
                    .iter()
                    .map(|ext| format!("*.{ext}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
        ]));
    }
    pick_result(runtime.run("zenity", &command)?, "zenity")
}
fn kdialog_pick(
    request: &super::FileDialog,
    folder: bool,
    runtime: &mut impl Runtime,
) -> Result<Option<std::path::PathBuf>, String> {
    let mut command = args(&[
        "--title",
        &request.title,
        if folder {
            "--getexistingdirectory"
        } else {
            "--getopenfilename"
        },
    ]);
    command.push(
        request
            .directory
            .as_deref()
            .unwrap_or(Path::new("."))
            .as_os_str()
            .to_owned(),
    );
    if !folder && !request.filters.is_empty() {
        command.push(
            request
                .filters
                .iter()
                .map(|(name, extensions)| {
                    format!(
                        "{}|{name}",
                        extensions
                            .iter()
                            .map(|ext| format!("*.{ext}"))
                            .collect::<Vec<_>>()
                            .join(" ")
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
                .into(),
        );
    }
    pick_result(runtime.run("kdialog", &command)?, "kdialog")
}
fn pick_result(reply: Reply, helper: &str) -> Result<Option<std::path::PathBuf>, String> {
    let path = reply.output.trim_end_matches(['\r', '\n']);
    match reply.code {
        Some(0) if !path.is_empty() => Ok(Some(path.into())),
        Some(1) if path.is_empty() && reply.error.trim().is_empty() => Ok(None),
        _ => Err(format!(
            "{helper} could not open the file chooser (status {:?}): {}",
            reply.code,
            reply.error.trim()
        )),
    }
}
pub(super) fn pick(
    request: &super::FileDialog,
    folder: bool,
    runtime: &mut impl Runtime,
) -> Option<std::path::PathBuf> {
    let mut errors = Vec::new();
    match zenity_pick(request, folder, runtime) {
        Ok(path) => return path,
        Err(error) => errors.push(error),
    }
    match kdialog_pick(request, folder, runtime) {
        Ok(path) => return path,
        Err(error) => errors.push(error),
    }
    let prompt = format!(
        "{}\nPaste the full {} name without quotes, or press Enter to go back: ",
        request.title,
        if folder { "folder" } else { "file" }
    );
    match runtime.read_line(&prompt) {
        Ok(Some(path)) if !path.is_empty() => Some(path.into()),
        Ok(_) => None,
        Err(error) => {
            errors.push(error);
            unavailable(runtime, &request.title, &errors);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    #[derive(Default)]
    struct FakeRuntime {
        replies: VecDeque<Result<Reply, String>>,
        lines: VecDeque<Result<Option<String>, String>>,
        commands: Vec<(String, Vec<OsString>)>,
        prompts: Vec<String>,
        reports: Vec<String>,
    }
    impl Runtime for FakeRuntime {
        fn run(&mut self, program: &str, args: &[OsString]) -> Result<Reply, String> {
            self.commands.push((program.into(), args.into()));
            self.replies.pop_front().expect("unexpected command")
        }
        fn read_line(&mut self, prompt: &str) -> Result<Option<String>, String> {
            self.prompts.push(prompt.into());
            self.lines.pop_front().unwrap_or(Err("No terminal".into()))
        }
        fn report(&mut self, message: &str) {
            self.reports.push(message.into());
        }
    }
    fn question() -> MessageDialog {
        MessageDialog::new()
            .set_title("OpenMT2001 setup")
            .set_description("Choose your files.")
            .set_buttons(MessageButtons::YesNoCancelCustom(
                "Folder".into(),
                "ISO".into(),
                "Cancel setup".into(),
            ))
    }
    fn reply(code: i32, output: &str, error: &str) -> Result<Reply, String> {
        Ok(Reply {
            code: Some(code),
            output: output.into(),
            error: error.into(),
        })
    }
    #[test]
    fn missing_or_failed_zenity_uses_kdialog_without_a_terminal() {
        for failure in [Err("not found".into()), reply(1, "", "Cannot open display")] {
            let mut runtime = FakeRuntime {
                replies: [failure, reply(1, "", "")].into(),
                ..Default::default()
            };
            assert_eq!(
                message(&question(), &mut runtime),
                MessageDialogResult::Custom("ISO".into())
            );
            assert_eq!(
                runtime
                    .commands
                    .iter()
                    .map(|c| c.0.as_str())
                    .collect::<Vec<_>>(),
                ["zenity", "kdialog"]
            );
            assert!(runtime.prompts.is_empty());
        }
    }
    #[test]
    fn user_cancel_does_not_launch_another_helper() {
        let mut runtime = FakeRuntime {
            replies: [reply(1, "", "")].into(),
            ..Default::default()
        };
        assert_eq!(
            message(&question(), &mut runtime),
            MessageDialogResult::Cancel
        );
        assert_eq!(runtime.commands.len(), 1);
        assert!(runtime.reports.is_empty());
    }
    #[test]
    fn extra_zenity_button_is_not_mistaken_for_cancel() {
        let mut runtime = FakeRuntime {
            replies: [reply(1, "ISO\n", "")].into(),
            ..Default::default()
        };
        assert_eq!(
            message(&question(), &mut runtime),
            MessageDialogResult::Custom("ISO".into())
        );
    }
    #[test]
    fn both_helpers_failed_uses_numbered_terminal_prompt_and_retries_bad_input() {
        let mut runtime = FakeRuntime {
            replies: [Err("zenity missing".into()), Err("kdialog missing".into())].into(),
            lines: [Ok(Some("bad".into())), Ok(Some("1".into()))].into(),
            ..Default::default()
        };
        assert_eq!(
            message(&question(), &mut runtime),
            MessageDialogResult::Custom("Folder".into())
        );
        assert!(runtime.prompts[0].contains("1: Folder\n2: ISO"));
        assert!(runtime.prompts[1].contains("not listed"));
        assert!(runtime.reports.is_empty());
    }
    #[test]
    fn no_ui_reports_engine_recovery_instructions_and_log_is_bounded() {
        let mut runtime = FakeRuntime {
            replies: [Err("zenity missing".into()), Err("kdialog failed".into())].into(),
            ..Default::default()
        };
        assert_eq!(
            message(&question(), &mut runtime),
            MessageDialogResult::Cancel
        );
        let text = &runtime.reports[0];
        assert!(text.contains("sudo apt install zenity"));
        assert!(text.contains("--setup --source"));
        assert!(text.contains("Choose your files."));
        let temp = tempfile::tempdir().unwrap();
        let log = temp.path().join("engine/setup.log");
        write_log(&log, text).unwrap();
        assert_eq!(std::fs::read_to_string(&log).unwrap(), *text);
        write_log(&log, &"x".repeat(10_000)).unwrap();
        assert_eq!(std::fs::metadata(&log).unwrap().len(), 4096);
    }
    #[test]
    fn fatal_messages_also_use_the_visible_fallback() {
        let mut runtime = FakeRuntime {
            replies: [Err("missing".into()), reply(0, "", "")].into(),
            ..Default::default()
        };
        assert_eq!(
            message(
                &MessageDialog::new().set_description("Please choose a different folder."),
                &mut runtime
            ),
            MessageDialogResult::Ok
        );
        assert!(runtime.commands[1].1.iter().any(|arg| {
            arg.to_string_lossy()
                .contains("Please choose a different folder.")
        }));
    }
    #[test]
    fn folder_and_file_pickers_use_helpers_directly_and_preserve_path_whitespace() {
        for folder in [false, true] {
            let mut runtime = FakeRuntime {
                replies: [reply(0, " /invented folder/é.iso \n", "")].into(),
                ..Default::default()
            };
            let request = super::super::FileDialog::new()
                .set_title("Choose your files")
                .set_directory("/invented start")
                .add_filter("Disc image", &["iso"]);
            assert_eq!(
                pick(&request, folder, &mut runtime),
                Some(" /invented folder/é.iso ".into())
            );
            assert_eq!(runtime.commands[0].0, "zenity");
            assert!(runtime.commands[0].1.contains(&"Choose your files".into()));
            assert_eq!(
                runtime.commands[0].1.contains(&"--directory".into()),
                folder
            );
        }
    }
    #[test]
    fn picker_failure_falls_back_but_cancel_stays_cancelled() {
        let request = super::super::FileDialog::new().set_title("Choose a folder");
        let mut runtime = FakeRuntime {
            replies: [
                Err("display failed".into()),
                reply(0, "/invented folder\n", ""),
            ]
            .into(),
            ..Default::default()
        };
        assert_eq!(
            pick(&request, true, &mut runtime),
            Some("/invented folder".into())
        );
        assert_eq!(runtime.commands[1].0, "kdialog");
        let mut runtime = FakeRuntime {
            replies: [reply(1, "", "")].into(),
            ..Default::default()
        };
        assert_eq!(pick(&request, true, &mut runtime), None);
        assert_eq!(runtime.commands.len(), 1);
    }
    #[test]
    fn picker_can_recover_in_terminal_or_leave_retained_help() {
        let request = super::super::FileDialog::new().set_title("Choose your disc");
        let failures = || [Err("zenity missing".into()), Err("kdialog missing".into())].into();
        let mut runtime = FakeRuntime {
            replies: failures(),
            lines: [Ok(Some("/invented disc.iso".into()))].into(),
            ..Default::default()
        };
        assert_eq!(
            pick(&request, false, &mut runtime),
            Some("/invented disc.iso".into())
        );
        let mut runtime = FakeRuntime {
            replies: failures(),
            ..Default::default()
        };
        assert_eq!(pick(&request, false, &mut runtime), None);
        assert!(runtime.reports[0].contains("Choose your disc"));
        assert!(runtime.reports[0].contains("--source"));
    }
}
