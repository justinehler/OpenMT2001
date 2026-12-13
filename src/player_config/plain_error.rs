//! First-start failures in words a player can act on. A window, graphics or
//! folder failure reaches the user as the library's own text ("os error at
//! /…/winit-0.30.13/src/…: neither WAYLAND_DISPLAY nor … is set"), which names
//! build paths and crates and says nothing about what to do. `plain` puts one
//! plain sentence first, and never shows a build path.

pub const NO_DESKTOP: &str = "OpenMT2001 needs a desktop session to open a window. Launch it from your file manager or app menu instead of a text-only shell or SSH.\nTo run setup from a terminal instead: ./openmt2001 --setup --source \"/path/to/game-folder-or-disc.iso\"";

fn no_graphics(os: &str) -> String {
    let (api, help) = match os {
        "windows" => (
            "DirectX 12",
            "Install or update your graphics driver (NVIDIA, AMD, or Intel)",
        ),
        "macos" => ("Metal", "Update macOS; this Mac may be too old for Metal"),
        _ => (
            "Vulkan",
            "Install or update your Vulkan graphics driver (Ubuntu/Debian/Fedora: mesa-vulkan-drivers; Arch: vulkan-icd-loader plus your GPU's Vulkan driver)",
        ),
    };
    format!(
        "OpenMT2001 couldn't find a supported graphics driver ({api} is required).\n{help}, then launch OpenMT2001 again."
    )
}

fn missing_library(name: &str) -> String {
    format!(
        "OpenMT2001 couldn't load {name}. Install the system package that provides it (on Ubuntu/Debian, find it with: apt-file search {name}), then launch again."
    )
}

/// What a folder or file failure means, from the operating system's code.
fn folder_problem(code: i32, os: &str) -> Option<&'static str> {
    let windows = os == "windows";
    Some(match code {
        13 | 1 if !windows => {
            "OpenMT2001 doesn't have permission to write to a folder it needs. Check folder permissions or choose a writable location."
        }
        5 if windows => {
            "OpenMT2001 doesn't have permission to write to a folder it needs. Check that your account can write to it."
        }
        28 | 112 => "Your disk is full. Free up some space and launch OpenMT2001 again.",
        30 => "OpenMT2001 tried to write to a read-only disk. Choose a writable location.",
        20 if !windows => {
            "OpenMT2001 needs a folder here, but a file with that name already exists. Rename or remove it, or choose another folder."
        }
        267 if windows => {
            "OpenMT2001 needs a folder here, but a file with that name already exists. Rename or remove it, or choose another folder."
        }
        _ => return None,
    })
}

fn mentions(raw: &str, patterns: &[&str]) -> bool {
    let raw = raw.to_ascii_lowercase();
    patterns
        .iter()
        .any(|p| raw.contains(&p.to_ascii_lowercase()))
}

/// True for text that came out of a crate: a build path or a crate source file.
fn is_build_path(token: &str) -> bool {
    [
        "/registry/src/",
        "\\registry\\src\\",
        "/rustc/",
        "\\rustc\\",
        "/.cargo/",
        "\\.cargo\\",
        "/cargo/registry",
    ]
    .iter()
    .any(|marker| token.contains(marker))
}

/// The text without crate source locations ("os error at /…/mod.rs:765: …").
pub fn without_build_paths(raw: &str) -> String {
    raw.lines()
        .map(|line| {
            let mut kept: Vec<&str> = Vec::new();
            for token in line.split_whitespace() {
                if is_build_path(token) {
                    if kept.last() == Some(&"at") {
                        kept.pop();
                    }
                    continue;
                }
                kept.push(token);
            }
            let text = kept.join(" ");
            text.strip_prefix("os error ").unwrap_or(&text).to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn os_error_code(raw: &str) -> Option<i32> {
    let start = raw.rfind("(os error ")? + "(os error ".len();
    let digits: String = raw[start..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

fn library_name(raw: &str) -> Option<String> {
    raw.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+')))
        .find(|word| word.starts_with("lib") && word.contains(".so"))
        .map(str::to_owned)
}

fn for_os(raw: &str, os: &str) -> String {
    if mentions(
        raw,
        &[
            "neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY",
            "failed to open connection to x server",
            "failed to open display",
            "cannot open display",
            "failed to connect to the wayland",
            "xopendisplay failed",
        ],
    ) {
        return NO_DESKTOP.into();
    }
    if mentions(
        raw,
        &[
            "no suitable graphics adapter",
            "could not find a graphics driver",
            "unable to find a valid gpu",
            "vulkan drivers/libraries could not be loaded",
            "requestadaptererror",
        ],
    ) {
        return no_graphics(os);
    }
    if mentions(raw, &["cannot open shared object file", "failed to load"])
        && let Some(name) = library_name(raw)
    {
        return missing_library(&name);
    }
    if raw
        .lines()
        .any(|line| line.split_whitespace().any(is_build_path))
    {
        let detail = without_build_paths(raw);
        return format!("OpenMT2001 couldn't open a window.\n\nDetail: {detail}");
    }
    if let Some(sentence) = os_error_code(raw).and_then(|code| folder_problem(code, os))
        && !raw.starts_with(sentence)
    {
        return format!("{sentence}\n\n{raw}");
    }
    raw.to_owned()
}

/// A failure message with a plain first sentence when its cause is one that a
/// person can fix, and never with a build path. Text that is already plain
/// comes back unchanged.
pub fn plain(raw: &str) -> String {
    for_os(raw, std::env::consts::OS)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINIT: &str = "os error at /opt/invented/cargo/registry/src/index.crates.io-0000000000000000/winit-0.30.13/src/platform_impl/linux/mod.rs:765: neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set.";

    fn assert_plain(text: &str) {
        for forbidden in ["registry", "winit-", ".rs:", "/cargo/", "os error at"] {
            assert!(!text.contains(forbidden), "{forbidden} in:\n{text}");
        }
    }

    #[test]
    fn a_missing_desktop_session_is_one_plain_message_without_the_crate_path() {
        for raw in [
            WINIT,
            "Failed to open connection to X server: no display",
            "Gtk-WARNING: cannot open display: ",
        ] {
            let text = for_os(raw, "linux");
            assert!(
                text.starts_with("OpenMT2001 needs a desktop session"),
                "{text}"
            );
            assert!(text.contains("--setup"));
            assert_plain(&text);
        }
    }

    #[test]
    fn a_missing_graphics_adapter_names_the_driver_for_each_system() {
        let raw = "No suitable graphics adapter found; noop support not compiled in, vulkan drivers/libraries could not be loaded, metal support not compiled in";
        let linux = for_os(raw, "linux");
        assert!(linux.starts_with("OpenMT2001 couldn't find a supported graphics driver"));
        assert!(linux.contains("Vulkan") && linux.contains("mesa-vulkan-drivers"));
        assert!(for_os(raw, "windows").contains("DirectX 12"));
        assert!(for_os(raw, "macos").contains("Metal"));
        assert!(!linux.contains("noop support"));
    }

    #[test]
    fn a_missing_system_library_names_it() {
        let text = for_os(
            "failed to load libxkbcommon-x11.so.0: cannot open shared object file",
            "linux",
        );
        assert!(text.starts_with("OpenMT2001 couldn't load "));
        assert!(text.contains("libxkbcommon-x11.so.0"));
    }

    #[test]
    fn any_other_text_with_a_build_path_gets_a_plain_first_line_and_loses_the_path() {
        let raw = "os error at /home/runner/.cargo/registry/src/x/winit-0.30.13/src/lib.rs:12: something unexpected happened";
        let text = for_os(raw, "linux");
        assert!(text.starts_with("OpenMT2001 couldn't open a window.\n"));
        assert!(text.contains("something unexpected happened"));
        assert_plain(&text);
        assert_eq!(
            without_build_paths("a at /x/.cargo/registry/src/y/z.rs:1: b"),
            "a b"
        );
    }

    #[test]
    fn folder_failures_get_a_first_line_and_keep_the_path_the_person_needs() {
        let raw = "/home/invented/.config/OpenMT2001/config.json: Permission denied (os error 13)";
        let text = for_os(raw, "linux");
        assert!(text.starts_with("OpenMT2001 doesn't have permission"));
        assert!(text.ends_with(raw));
        let text = for_os(
            "/home/i/.config/OpenMT2001/config.json: Not a directory (os error 20)",
            "linux",
        );
        assert!(text.starts_with(
            "OpenMT2001 needs a folder here, but a file with that name already exists."
        ));
        assert!(for_os("x (os error 28)", "linux").starts_with("Your disk is full."));
        assert!(for_os("x (os error 30)", "linux").contains("read-only"));
        assert!(
            for_os(r"C:\x: Access is denied. (os error 5)", "windows")
                .starts_with("OpenMT2001 doesn't have permission")
        );
        assert!(for_os(r"C:\x (os error 267)", "windows").contains("a file with that name"));
        // A missing file is not a folder problem: those messages explain themselves.
        for (raw, os) in [
            ("x: No such file or directory (os error 2)", "linux"),
            (r"x (os error 3)", "windows"),
            // Windows code 5 and Unix code 2 mean other things on the other system.
            ("x (os error 5)", "linux"),
            ("x (os error 2)", "windows"),
        ] {
            assert_eq!(for_os(raw, os), raw);
        }
    }

    #[test]
    fn plain_text_is_unchanged_and_the_result_is_stable() {
        for raw in [
            "Setup closed without starting the game.",
            "Missing file: 'invented/mc.exe'",
            "",
        ] {
            assert_eq!(for_os(raw, "linux"), raw);
        }
        for raw in [
            WINIT,
            "x (os error 13)",
            "No suitable graphics adapter found",
        ] {
            let once = for_os(raw, "linux");
            assert_eq!(for_os(&once, "linux"), once, "{raw}");
        }
    }
}
