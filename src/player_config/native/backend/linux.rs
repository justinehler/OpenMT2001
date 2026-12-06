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
    /// Like `run`, with `input` written to the helper's standard input.
    fn run_with_input(
        &mut self,
        program: &str,
        args: &[OsString],
        input: &str,
    ) -> Result<Reply, String>;
    fn read_line(&mut self, prompt: &str) -> Result<Option<String>, String>;
    /// Whether this session has a display to open a window on.
    fn has_display(&self) -> bool {
        true
    }
    /// Shows `text` in a window of the engine's own, waiting until it is
    /// closed, for a start with no helper program and no terminal. `Err`
    /// carries the plain reason no window could be shown (empty if unknown).
    fn show_window(&mut self, _text: &str) -> Result<(), String> {
        Err(String::new())
    }
    /// Shows `message` and saves it, with `log_only`, to the setup log.
    fn report(&mut self, message: &str, log_only: &str);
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
            .map_err(|e| spawn_error(program, &e))?;
        Ok(Reply {
            code: output.status.code(),
            output: String::from_utf8(output.stdout).map_err(|e| e.to_string())?,
            error: String::from_utf8_lossy(&output.stderr).into(),
        })
    }
    fn run_with_input(
        &mut self,
        program: &str,
        args: &[OsString],
        input: &str,
    ) -> Result<Reply, String> {
        use std::io::Write;
        use std::process::Stdio;
        let mut child = std::process::Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| spawn_error(program, &e))?;
        // The helper may exit before reading everything; its status matters, not this write.
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(input.as_bytes());
        }
        let output = child.wait_with_output().map_err(|e| e.to_string())?;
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
    fn show_window(&mut self, text: &str) -> Result<(), String> {
        if std::env::var_os("CI").is_some() || SHOWN.swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(String::new());
        }
        super::super::super::disc::progress::show_message(text)
    }
    fn has_display(&self) -> bool {
        ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
            .iter()
            .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
    }
    fn report(&mut self, message: &str, log_only: &str) {
        self.failure = Some(message.into());
        // Every later dialog in the same run fails the same way; the message
        // is shown and saved once. The caller prints the failure it returns.
        if REPORTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let message = &format!("{message}{log_only}");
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
#[cfg(target_os = "linux")]
static REPORTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(target_os = "linux")]
static SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// A helper that is not installed is named, not described by the system's code.
#[cfg(target_os = "linux")]
fn spawn_error(program: &str, error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound {
        format!("{program} is not installed")
    } else {
        format!("{program} could not be started: {error}")
    }
}
fn write_log(path: &Path, message: &str) -> std::io::Result<()> {
    let text: String = message.chars().take(4096).collect();
    crate::durable_write::write(path, text.as_bytes())
}
const TERMINAL_ROUTE: &str = "Or set up from a terminal: ./openmt2001 --setup --source \"/path/to/your/game-folder-or-disc.iso\"";
/// Why no setup window could be shown, in words for a person, for the person
/// who double-clicked the game and has no terminal.
fn help_text(desktop: bool, installed: bool) -> String {
    if desktop {
        return super::super::super::plain_error::NO_DESKTOP.into();
    }
    format!(
        "OpenMT2001 shows its setup questions in windows made by a helper program, zenity, and {}\nInstall it, then open OpenMT2001 again:\n  Ubuntu or Debian: sudo apt install zenity\n  Fedora: sudo dnf install zenity\n  Arch: sudo pacman -S zenity\n{TERMINAL_ROUTE}",
        if installed {
            "it did not work here."
        } else {
            "it is not installed."
        }
    )
}
/// Words for a helper's exit status in a failure message.
fn status_text(code: Option<i32>) -> String {
    match code {
        Some(code) => format!("status {code}"),
        None => "stopped without a status".into(),
    }
}
/// zenity and kdialog write toolkit warnings to stderr even when they work
/// (GTK says "Unable to acquire session bus" whenever there is no D-Bus
/// session), so stderr never decides between "cancelled" and "failed". The one
/// message that does is a display that could not be opened: the helper then
/// exits with status 1, the same as a cancel, without showing any window.
fn display_unavailable(error: &str) -> bool {
    let error = error.to_ascii_lowercase();
    [
        "failed to open display",
        "cannot open display",
        "could not connect to display",
        "cannot connect to x server",
        "unable to init server",
    ]
    .iter()
    .any(|text| error.contains(text))
}
/// A failure's first line is for the user; the helper's own stderr follows it
/// and is kept for the setup log only.
fn helper_error(summary: &str, reply: &Reply) -> String {
    let note = if display_unavailable(&reply.error) {
        "; no display could be opened"
    } else {
        ""
    };
    format!(
        "{summary} ({}{note})\n{}",
        status_text(reply.code),
        reply.error.trim()
    )
}
fn in_window(runtime: &mut impl Runtime, text: &str) -> Result<(), String> {
    runtime.show_window(&format!(
        "{text}\n\nClose this window with Enter or Escape."
    ))
}
/// `fatal` is the text of an error box that could not be shown: the person
/// needs that error, not the advice about the helper, in the window.
fn unavailable(runtime: &mut impl Runtime, context: &str, fatal: Option<&str>, errors: &[String]) {
    let shown: Vec<&str> = errors
        .iter()
        .map(|error| error.lines().next().unwrap_or(""))
        .collect();
    let raw: Vec<&str> = errors
        .iter()
        .flat_map(|error| error.lines().skip(1))
        .filter(|line| !line.trim().is_empty())
        .collect();
    let desktop = !runtime.has_display() || shown.iter().any(|line| line.contains("no display"));
    let installed = !shown
        .iter()
        .filter(|line| line.starts_with("zenity"))
        .all(|line| line.ends_with("is not installed"));
    // The question that could not be shown belongs to the log, not the message.
    let log_only = format!(
        "\n\nQuestion: {context}\n\nDetails: {}{}",
        shown.join("; "),
        if raw.is_empty() {
            String::new()
        } else {
            format!("\n\nHelper output:\n{}", raw.join("\n"))
        }
    );
    let mut help = help_text(desktop, installed);
    // A double-click shows no terminal and the helper is what was missing: the
    // engine says it in a window of its own. With no display there is none.
    if let Some(error) = fatal {
        // An error box that could not be shown: its text is on standard error
        // already, so say it in the window if there is one and add nothing
        // about the helper.
        if !desktop {
            let _ = in_window(runtime, error);
        }
        return;
    }
    if !desktop && let Err(reason) = in_window(runtime, &help) {
        // No window either: the likely reason (no graphics driver) joins the text.
        if !reason.is_empty() {
            help = format!("{help}\n\n{reason}");
        }
    }
    runtime.report(&help, &log_only);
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
    let scrolling = request.scrollable && options.len() > 1;
    let mut command = if scrolling {
        // A text area that scrolls keeps the buttons on screen however long the text is.
        args(&[
            "--text-info",
            "--title",
            &request.title,
            "--width",
            "640",
            "--height",
            "560",
            "--ok-label",
            first,
        ])
    } else {
        args(&[
            "--no-markup",
            "--title",
            &request.title,
            "--text",
            &request.description,
            "--ok-label",
            first,
        ])
    };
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
        if !scrolling {
            command.push("--question".into());
        }
        command.extend(args(&["--cancel-label", &options.last().unwrap().0]));
        if options.len() == 3 {
            command.extend(args(&["--extra-button", &options[1].0]));
        }
    }
    let reply = if scrolling {
        runtime.run_with_input("zenity", &command, &request.description)?
    } else {
        runtime.run("zenity", &command)?
    };
    let output = reply.output.trim_end_matches(['\r', '\n']);
    let cancelled = reply.code == Some(1) && !display_unavailable(&reply.error);
    if options.len() == 3 && output == options[1].0 && (reply.code == Some(0) || cancelled) {
        return Ok(options[1].1.clone());
    }
    match reply.code {
        Some(0) if output.is_empty() => Ok(result.clone()),
        _ if cancelled && output.is_empty() => Ok(MessageDialogResult::Cancel),
        _ => Err(helper_error("zenity failed", &reply)),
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
    let displayed = !display_unavailable(&reply.error);
    match reply.code {
        Some(0) => Ok(options[0].1.clone()),
        Some(1) if displayed && options.len() > 1 => Ok(options[1].1.clone()),
        Some(2) if displayed && options.len() == 3 => Ok(MessageDialogResult::Cancel),
        _ => Err(helper_error("kdialog failed", &reply)),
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
                    (matches!(request.level, super::MessageLevel::Error) && options.len() == 1)
                        .then_some(request.description.as_str()),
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
        Some(1) if path.is_empty() && !display_unavailable(&reply.error) => Ok(None),
        _ => Err(helper_error(
            &format!("{helper} could not open the file chooser"),
            &reply,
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
            unavailable(runtime, &request.title, None, &errors);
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
        log_only: Vec<String>,
        inputs: Vec<String>,
        no_display: bool,
        windows: Vec<String>,
        window_error: Option<String>,
    }
    impl Runtime for FakeRuntime {
        fn run(&mut self, program: &str, args: &[OsString]) -> Result<Reply, String> {
            self.commands.push((program.into(), args.into()));
            self.replies.pop_front().expect("unexpected command")
        }
        fn run_with_input(
            &mut self,
            program: &str,
            args: &[OsString],
            input: &str,
        ) -> Result<Reply, String> {
            self.inputs.push(input.into());
            self.run(program, args)
        }
        fn read_line(&mut self, prompt: &str) -> Result<Option<String>, String> {
            self.prompts.push(prompt.into());
            self.lines.pop_front().unwrap_or(Err("No terminal".into()))
        }
        fn has_display(&self) -> bool {
            !self.no_display
        }
        fn show_window(&mut self, text: &str) -> Result<(), String> {
            self.windows.push(text.into());
            self.window_error.clone().map_or(Ok(()), Err)
        }
        fn report(&mut self, message: &str, log_only: &str) {
            self.reports.push(message.into());
            self.log_only.push(log_only.into());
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
        assert!(
            !text.contains("Choose your files."),
            "the question is for the log"
        );
        assert!(runtime.log_only[0].contains("Choose your files."));
        let temp = tempfile::tempdir().unwrap();
        let log = temp.path().join("engine/setup.log");
        let text = &format!("{text}{}", runtime.log_only[0]);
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
        assert!(runtime.log_only[0].contains("Choose your disc"));
        assert!(runtime.reports[0].contains("--source"));
    }
    const SESSION_BUS_WARNING: &str = "(zenity:4242): Gtk-WARNING **: 10:00:00.000: Unable to acquire session bus: Could not connect: No such file or directory";
    #[test]
    fn zenity_cancel_is_a_cancel_even_with_gtk_warnings_on_stderr() {
        let mut runtime = FakeRuntime {
            replies: [reply(1, "", SESSION_BUS_WARNING)].into(),
            ..Default::default()
        };
        assert_eq!(
            message(&question(), &mut runtime),
            MessageDialogResult::Cancel
        );
        assert_eq!(runtime.commands.len(), 1, "no other helper may be tried");
        assert!(runtime.reports.is_empty());
        assert!(runtime.prompts.is_empty());
    }
    #[test]
    fn extra_button_and_pickers_ignore_gtk_warnings_too() {
        let mut runtime = FakeRuntime {
            replies: [reply(1, "ISO\n", SESSION_BUS_WARNING)].into(),
            ..Default::default()
        };
        assert_eq!(
            message(&question(), &mut runtime),
            MessageDialogResult::Custom("ISO".into())
        );
        let request = super::super::FileDialog::new().set_title("Choose a folder");
        let mut runtime = FakeRuntime {
            replies: [reply(1, "", SESSION_BUS_WARNING)].into(),
            ..Default::default()
        };
        assert_eq!(pick(&request, true, &mut runtime), None);
        assert_eq!(runtime.commands.len(), 1);
        assert!(runtime.reports.is_empty());
    }
    #[test]
    fn kdialog_cancel_ignores_stderr_text() {
        let mut runtime = FakeRuntime {
            replies: [
                Err("zenity missing".into()),
                reply(2, "", "qt.qpa.xcb: warning"),
            ]
            .into(),
            ..Default::default()
        };
        assert_eq!(
            message(&question(), &mut runtime),
            MessageDialogResult::Cancel
        );
        assert!(runtime.reports.is_empty());
    }
    #[test]
    fn zenity_timeout_status_is_a_helper_failure_without_gtk_text_on_screen() {
        let mut runtime = FakeRuntime {
            replies: [
                reply(5, "", SESSION_BUS_WARNING),
                reply(5, "", "Qt: warning"),
            ]
            .into(),
            ..Default::default()
        };
        assert_eq!(
            message(&question(), &mut runtime),
            MessageDialogResult::Cancel
        );
        assert_eq!(runtime.commands.len(), 2, "kdialog is tried next");
        let shown = &runtime.reports[0];
        assert!(shown.contains("sudo apt install zenity"));
        assert!(shown.contains("did not work here"));
        assert!(!shown.contains("Gtk-WARNING"));
        assert!(!shown.contains("session bus"));
        assert!(runtime.log_only[0].contains("zenity failed (status 5)"));
        assert!(runtime.log_only[0].contains("Unable to acquire session bus"));
    }
    #[test]
    fn missing_zenity_and_kdialog_still_show_the_install_help() {
        let mut runtime = FakeRuntime {
            replies: [
                Err("zenity is not installed".into()),
                Err("kdialog is not installed".into()),
            ]
            .into(),
            ..Default::default()
        };
        assert_eq!(
            message(&question(), &mut runtime),
            MessageDialogResult::Cancel
        );
        let shown = &runtime.reports[0];
        assert!(shown.starts_with("OpenMT2001 shows its setup questions"));
        assert!(shown.contains("zenity, and it is not installed."));
        for line in [
            "Ubuntu or Debian: sudo apt install zenity",
            "Fedora: sudo dnf install zenity",
            "Arch: sudo pacman -S zenity",
            "--setup --source",
        ] {
            assert!(shown.contains(line), "{line}");
        }
        assert!(!shown.contains("os error") && !shown.contains("Details"));
        assert_eq!(runtime.reports.len(), 1, "said once");
    }
    #[test]
    fn a_display_that_cannot_open_is_a_failure_not_a_cancel() {
        let mut runtime = FakeRuntime {
            replies: [
                reply(1, "", "(zenity:1): Gtk-WARNING **: Failed to open display"),
                Err("kdialog missing".into()),
            ]
            .into(),
            ..Default::default()
        };
        message(&question(), &mut runtime);
        assert_eq!(runtime.commands.len(), 2);
        assert!(runtime.reports[0].starts_with("OpenMT2001 needs a desktop session"));
        assert!(runtime.log_only[0].contains("no display could be opened"));
        assert!(!runtime.reports[0].contains("Gtk-WARNING"));
        assert!(
            !runtime.reports[0].contains("install"),
            "zenity is not the cause"
        );
    }
    #[test]
    fn a_session_without_a_display_names_the_desktop_not_the_helper() {
        let mut runtime = FakeRuntime {
            replies: [
                Err("zenity is not installed".into()),
                Err("kdialog is not installed".into()),
            ]
            .into(),
            no_display: true,
            ..Default::default()
        };
        message(&question(), &mut runtime);
        assert!(runtime.reports[0].starts_with("OpenMT2001 needs a desktop session"));
        assert!(runtime.reports[0].contains("--setup --source"));
    }
    #[test]
    fn scrollable_text_is_sent_to_zenity_on_standard_input_with_all_buttons() {
        let mut request = question();
        request.scrollable = true;
        request.description = "Line one\nLine two".into();
        let mut runtime = FakeRuntime {
            replies: [reply(1, "ISO\n", SESSION_BUS_WARNING)].into(),
            ..Default::default()
        };
        assert_eq!(
            message(&request, &mut runtime),
            MessageDialogResult::Custom("ISO".into())
        );
        let command: Vec<_> = runtime.commands[0]
            .1
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(command[0], "--text-info");
        assert!(!command.contains(&"--text".to_string()));
        assert!(command.windows(2).any(|w| w == ["--extra-button", "ISO"]));
        assert!(
            command
                .windows(2)
                .any(|w| w == ["--cancel-label", "Cancel setup"])
        );
        assert_eq!(runtime.inputs, ["Line one\nLine two"]);
    }
    fn kdialog_args(request: &MessageDialog) -> Vec<String> {
        let mut runtime = FakeRuntime {
            replies: [Err("zenity is not installed".into()), reply(0, "", "")].into(),
            ..Default::default()
        };
        message(request, &mut runtime);
        runtime.commands[1]
            .1
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }
    #[test]
    fn kdialog_gets_each_button_layout_with_the_engine_labels_and_escaped_text() {
        let three = kdialog_args(&question().set_description("Use <b>this</b> & that\nnext"));
        assert_eq!(
            three,
            [
                "--title",
                "OpenMT2001 setup",
                "--yesnocancel",
                "<qt>Use &lt;b&gt;this&lt;/b&gt; &amp; that<br/>next</qt>",
                "--yes-label",
                "Folder",
                "--no-label",
                "ISO",
                "--cancel-label",
                "Cancel setup"
            ]
        );
        let two = kdialog_args(
            &MessageDialog::new()
                .set_title("Copy")
                .set_description("Continue?")
                .set_buttons(MessageButtons::OkCancel),
        );
        assert_eq!(two[2], "--yesno");
        assert_eq!(&two[4..], ["--yes-label", "OK", "--no-label", "Cancel"]);
        for (level, flag) in [
            (super::super::MessageLevel::Error, "--error"),
            (super::super::MessageLevel::Warning, "--sorry"),
            (super::super::MessageLevel::Info, "--msgbox"),
        ] {
            let one = kdialog_args(
                &MessageDialog::new()
                    .set_description("Done")
                    .set_level(level)
                    .set_buttons(MessageButtons::Ok),
            );
            assert_eq!(one[2], flag);
        }
    }
    #[test]
    fn kdialog_answers_map_to_the_same_choices_as_zenity() {
        let answer = |request: &MessageDialog, code: i32, stderr: &str| {
            let mut runtime = FakeRuntime {
                replies: [
                    Err("zenity is not installed".into()),
                    reply(code, "", stderr),
                ]
                .into(),
                ..Default::default()
            };
            (message(request, &mut runtime), runtime.reports.len())
        };
        // Yes, No and Cancel of a three-button question.
        assert_eq!(
            answer(&question(), 0, ""),
            (MessageDialogResult::Custom("Folder".into()), 0)
        );
        assert_eq!(
            answer(&question(), 1, ""),
            (MessageDialogResult::Custom("ISO".into()), 0)
        );
        assert_eq!(answer(&question(), 2, ""), (MessageDialogResult::Cancel, 0));
        // A two-button question: No is Cancel.
        let two = MessageDialog::new()
            .set_description("Continue?")
            .set_buttons(MessageButtons::OkCancel);
        assert_eq!(answer(&two, 0, ""), (MessageDialogResult::Ok, 0));
        assert_eq!(answer(&two, 1, ""), (MessageDialogResult::Cancel, 0));
        // Qt chatter on stderr never turns an answer into a failure, but a
        // display that could not be opened is a failure even with status 1.
        assert_eq!(
            answer(&question(), 2, "qt.qpa.xcb: could not connect").0,
            MessageDialogResult::Cancel
        );
        let (result, reports) = answer(&question(), 1, "kdialog: cannot connect to X server");
        assert_eq!((result, reports), (MessageDialogResult::Cancel, 1));
    }
    #[test]
    fn kdialog_pickers_get_the_start_folder_and_the_file_filter() {
        let request = super::super::FileDialog::new()
            .set_title("Choose your disc")
            .set_directory("/invented start")
            .add_filter("ISO disc image", &["iso"]);
        for (folder, flag) in [
            (true, "--getexistingdirectory"),
            (false, "--getopenfilename"),
        ] {
            let mut runtime = FakeRuntime {
                replies: [
                    Err("zenity is not installed".into()),
                    reply(0, "/invented/disc.iso\n", ""),
                ]
                .into(),
                ..Default::default()
            };
            assert_eq!(
                pick(&request, folder, &mut runtime),
                Some("/invented/disc.iso".into())
            );
            let args: Vec<_> = runtime.commands[1]
                .1
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            assert_eq!(
                &args[..4],
                ["--title", "Choose your disc", flag, "/invented start"]
            );
            assert_eq!(
                args.get(4).map(String::as_str),
                if folder {
                    None
                } else {
                    Some("*.iso|ISO disc image")
                }
            );
        }
        // Cancel in kdialog's chooser is a cancel, not a reason to ask in the terminal.
        let mut runtime = FakeRuntime {
            replies: [Err("zenity is not installed".into()), reply(1, "", "")].into(),
            ..Default::default()
        };
        assert_eq!(pick(&request, false, &mut runtime), None);
        assert!(runtime.prompts.is_empty() && runtime.reports.is_empty());
    }
    #[test]
    fn the_terminal_prompt_maps_numbers_enter_and_end_of_input() {
        let ask = |lines: Vec<Result<Option<String>, String>>| {
            let mut runtime = FakeRuntime {
                replies: [
                    Err("zenity is not installed".into()),
                    Err("kdialog is not installed".into()),
                ]
                .into(),
                lines: lines.into(),
                ..Default::default()
            };
            let result = message(&question(), &mut runtime);
            (result, runtime)
        };
        assert_eq!(
            ask(vec![Ok(Some(" 2 ".into()))]).0,
            MessageDialogResult::Custom("ISO".into())
        );
        assert_eq!(
            ask(vec![Ok(Some("3".into()))]).0,
            MessageDialogResult::Cancel
        );
        // Enter alone closes setup; so does the end of the input (Ctrl-D).
        for end in [Ok(Some(String::new())), Ok(Some("  ".into())), Ok(None)] {
            let (result, runtime) = ask(vec![end]);
            assert_eq!(result, MessageDialogResult::Cancel);
            assert!(
                runtime.reports.is_empty(),
                "a terminal answer is not a failure"
            );
        }
        // 0, 4 and words are not choices: the question is asked again.
        let (result, runtime) = ask(vec![
            Ok(Some("0".into())),
            Ok(Some("4".into())),
            Ok(Some("x".into())),
            Ok(Some("1".into())),
        ]);
        assert_eq!(result, MessageDialogResult::Custom("Folder".into()));
        assert_eq!(runtime.prompts.len(), 4);
        assert!(runtime.prompts[0].contains("Enter a number, or press Enter to close setup"));
        assert!(runtime.prompts[3].contains("not listed"));
        // A terminal that fails mid-question ends in the plain help, once.
        let (result, runtime) = ask(vec![Err("input closed".into())]);
        assert_eq!(result, MessageDialogResult::Cancel);
        assert_eq!(runtime.reports.len(), 1);
    }
    #[test]
    fn the_terminal_file_prompt_takes_a_pasted_name_and_enter_goes_back() {
        let request = super::super::FileDialog::new().set_title("Choose your disc");
        let ask = |folder: bool, line: Result<Option<String>, String>| {
            let mut runtime = FakeRuntime {
                replies: [
                    Err("zenity is not installed".into()),
                    Err("kdialog is not installed".into()),
                ]
                .into(),
                lines: [line].into(),
                ..Default::default()
            };
            (pick(&request, folder, &mut runtime), runtime)
        };
        let (picked, runtime) = ask(true, Ok(Some("/invented/my games/mt".into())));
        assert_eq!(picked, Some("/invented/my games/mt".into()));
        assert!(runtime.prompts[0].contains("Paste the full folder name"));
        let (picked, runtime) = ask(false, Ok(Some("/invented/disc.iso".into())));
        assert_eq!(picked, Some("/invented/disc.iso".into()));
        assert!(runtime.prompts[0].contains("Paste the full file name"));
        for end in [Ok(Some(String::new())), Ok(None)] {
            let (picked, runtime) = ask(false, end);
            assert_eq!(picked, None);
            assert!(runtime.reports.is_empty());
        }
    }
    #[test]
    fn a_display_failure_still_reaches_a_terminal_prompt_when_a_terminal_exists() {
        // Over SSH: no display, so both helpers fail, but the person can answer
        // in the terminal and setup goes on without any help text.
        let mut runtime = FakeRuntime {
            replies: [
                reply(1, "", "Gtk-WARNING **: cannot open display: "),
                reply(1, "", "kdialog: cannot connect to X server"),
            ]
            .into(),
            lines: [Ok(Some("2".into()))].into(),
            no_display: true,
            ..Default::default()
        };
        assert_eq!(
            message(&question(), &mut runtime),
            MessageDialogResult::Custom("ISO".into())
        );
        assert!(runtime.reports.is_empty());
    }
    #[test]
    fn no_helper_and_no_terminal_still_shows_one_plain_window() {
        let mut runtime = FakeRuntime {
            replies: [
                Err("zenity is not installed".into()),
                Err("kdialog is not installed".into()),
            ]
            .into(),
            ..Default::default()
        };
        assert_eq!(
            message(&question(), &mut runtime),
            MessageDialogResult::Cancel
        );
        assert_eq!(runtime.windows.len(), 1, "shown once");
        let shown = &runtime.windows[0];
        for line in [
            "zenity, and it is not installed.",
            "Ubuntu or Debian: sudo apt install zenity",
            "Fedora: sudo dnf install zenity",
            "Arch: sudo pacman -S zenity",
            "--setup --source",
            "Close this window with Enter or Escape.",
        ] {
            assert!(shown.contains(line), "{line}");
        }
        assert!(!shown.contains("os error") && !shown.contains("Details"));
        assert!(
            shown.starts_with(&runtime.reports[0]),
            "the window says what stderr says"
        );
    }
    #[test]
    fn the_window_is_not_tried_with_a_terminal_without_a_display_or_after_a_cancel() {
        // A terminal answers the question: no help text, no window.
        let mut runtime = FakeRuntime {
            replies: [
                Err("zenity is not installed".into()),
                Err("kdialog is not installed".into()),
            ]
            .into(),
            lines: [Ok(Some("3".into()))].into(),
            ..Default::default()
        };
        message(&question(), &mut runtime);
        assert!(runtime.windows.is_empty());
        // No display: there is nowhere to open a window.
        let mut runtime = FakeRuntime {
            replies: [
                Err("zenity is not installed".into()),
                Err("kdialog is not installed".into()),
            ]
            .into(),
            no_display: true,
            ..Default::default()
        };
        message(&question(), &mut runtime);
        assert!(runtime.windows.is_empty());
        assert!(runtime.reports[0].starts_with("OpenMT2001 needs a desktop session"));
        // A cancel in a helper is not a failure.
        let mut runtime = FakeRuntime {
            replies: [reply(1, "", "")].into(),
            ..Default::default()
        };
        message(&question(), &mut runtime);
        assert!(runtime.windows.is_empty());
    }
    #[test]
    fn a_window_that_cannot_open_leaves_the_text_for_standard_error_once() {
        let mut runtime = FakeRuntime {
            replies: [
                Err("zenity is not installed".into()),
                Err("kdialog is not installed".into()),
            ]
            .into(),
            window_error: Some(String::new()),
            ..Default::default()
        };
        assert_eq!(
            message(&question(), &mut runtime),
            MessageDialogResult::Cancel
        );
        assert_eq!(runtime.reports.len(), 1);
        assert_eq!(runtime.windows.len(), 1);
        assert!(
            !runtime.reports[0].contains("\n\n"),
            "no empty reason is added"
        );
    }
    #[test]
    fn no_helper_and_no_graphics_driver_name_the_driver_once() {
        let mut runtime = FakeRuntime {
            replies: [
                Err("zenity is not installed".into()),
                Err("kdialog is not installed".into()),
            ]
            .into(),
            window_error: Some(
                "OpenMT2001 could not find a graphics driver it can use. It needs a graphics card or driver that supports Vulkan."
                    .into(),
            ),
            ..Default::default()
        };
        message(&question(), &mut runtime);
        assert_eq!(runtime.reports.len(), 1);
        let text = &runtime.reports[0];
        assert!(text.starts_with("OpenMT2001 shows its setup questions"));
        assert!(text.contains("sudo apt install zenity"));
        assert!(text.ends_with("supports Vulkan."), "{text}");
        assert_eq!(text.matches("graphics driver").count(), 1);
    }
    #[test]
    fn an_error_box_that_cannot_be_shown_is_what_the_window_says() {
        let mut runtime = FakeRuntime {
            replies: [
                Err("zenity is not installed".into()),
                Err("kdialog is not installed".into()),
            ]
            .into(),
            ..Default::default()
        };
        let error = MessageDialog::new()
            .set_title("OpenMT2001")
            .set_level(super::super::MessageLevel::Error)
            .set_description("OpenMT2001 could not find a graphics driver it can use.");
        message(&error, &mut runtime);
        assert_eq!(runtime.windows.len(), 1);
        assert!(runtime.windows[0].starts_with("OpenMT2001 could not find a graphics driver"));
        assert!(!runtime.windows[0].contains("zenity"));
        // The error is already on standard error and the helper is not the
        // problem: no helper advice and no "setup help was saved" note.
        assert!(runtime.reports.is_empty());
    }
}
