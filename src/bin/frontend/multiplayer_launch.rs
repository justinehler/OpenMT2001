//! GUI network launch options from the v1.4 parser (0x4c7500).
use std::{iter::Peekable, net::IpAddr};

pub(crate) use openmt2001::network::DEFAULT_PORT;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Host,
    Join(IpAddr),
}

/// Maximum length in bytes accepted for a CLI or UI lobby password.
pub(crate) const MAX_PASSWORD_LEN: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Options {
    pub mode: Option<Mode>,
    pub port: u16,
    pub session_name: Option<Vec<u8>>,
    pub spectate: bool,
    pub password: Option<String>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            mode: None,
            port: DEFAULT_PORT,
            session_name: None,
            spectate: false,
            password: None,
        }
    }
}
impl Options {
    /// Consume the GUI's network switches (`-host`, `-join`, `-port`,
    /// `-sessionname`, `--spectate`/`-spectate`, `--password`/`-password`).
    /// Diagnostics go to the caller's log, never a panel. A missing value
    /// leaves the next switch untouched so valid options later in the command
    /// still take effect.
    pub fn consume(
        &mut self,
        option: &str,
        args: &mut Peekable<impl Iterator<Item = String>>,
        mut log: impl FnMut(String),
    ) -> bool {
        let option = option.to_ascii_lowercase();
        if option == "-host" {
            self.mode = Some(Mode::Host);
            return true;
        }
        if matches!(option.as_str(), "--spectate" | "-spectate") {
            self.spectate = true;
            if let Some(ip_text) = args.next_if(|value| value.parse::<IpAddr>().is_ok())
                && let Ok(address) = ip_text.parse::<IpAddr>()
            {
                self.mode = Some(Mode::Join(address));
            }
            return true;
        }
        if !matches!(
            option.as_str(),
            "-join" | "-port" | "-sessionname" | "--password" | "-password"
        ) {
            return false;
        }
        let Some(value) = args.next_if(|value| {
            !value.starts_with('-') || value.as_bytes().get(1).is_some_and(u8::is_ascii_digit)
        }) else {
            log(format!("Multiplayer: {option} requires a value"));
            return true;
        };
        match option.as_str() {
            "-join" => match value.parse() {
                Ok(address) => self.mode = Some(Mode::Join(address)),
                Err(_) => log("Multiplayer: -join requires an IP address".into()),
            },
            "-port" => match value.parse::<u16>() {
                Ok(port) if port != 0 => self.port = port,
                _ => log("Multiplayer: -port requires a number from 1 to 65535".into()),
            },
            "-sessionname" => {
                let name: Option<Vec<u8>> = value
                    .chars()
                    .map(crate::ui::text_field::windows_1252)
                    .collect();
                match name {
                    Some(name) if !name.is_empty() && name.iter().all(|&b| b >= 32) => {
                        // The original reads at most 31 code-page bytes.
                        self.session_name = Some(name.into_iter().take(31).collect());
                    }
                    _ => log("Multiplayer: invalid -sessionname value".into()),
                }
            }
            "--password" | "-password" => {
                if !value.is_empty()
                    && value.len() <= MAX_PASSWORD_LEN
                    && !value.bytes().any(|b| b == 0 || b < 32 || b == 127)
                {
                    self.password = Some(value);
                } else {
                    log("Multiplayer: invalid --password value".into());
                }
            }
            _ => unreachable!(),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> (Options, Vec<String>, Vec<String>) {
        let mut args = args.iter().map(|arg| (*arg).to_owned()).peekable();
        let mut options = Options::default();
        let mut log = vec![];
        let mut other = vec![];
        while let Some(arg) = args.next() {
            if !options.consume(&arg, &mut args, |line| log.push(line)) {
                other.push(arg);
            }
        }
        (options, log, other)
    }

    #[test]
    fn multiplayer_launch_each_option_and_defaults() {
        assert_eq!(parse(&[]).0.port, 2310);
        assert_eq!(parse(&["-host"]).0.mode, Some(Mode::Host));
        assert_eq!(
            parse(&["-join", "127.0.0.1"]).0.mode,
            Some(Mode::Join("127.0.0.1".parse().unwrap()))
        );
        assert_eq!(parse(&["-port", "2500"]).0.port, 2500);
        assert_eq!(
            parse(&["-sessionname", "Game night"]).0.session_name,
            Some(b"Game night".to_vec())
        );
    }

    #[test]
    fn multiplayer_launch_combinations_case_order_and_code_page_name() {
        let (options, log, other) = parse(&[
            "-PORT",
            "65535",
            "-HOST",
            "-SESSIONNAME",
            "Café night",
            "--menu",
            "-JoIn",
            "::1",
        ]);
        assert_eq!(options.port, 65535);
        assert_eq!(options.mode, Some(Mode::Join("::1".parse().unwrap())));
        assert_eq!(options.session_name.unwrap(), b"Caf\xe9 night");
        assert!(log.is_empty());
        assert_eq!(other, ["--menu"]);
        assert_eq!(
            parse(&["-join", "127.0.0.1", "-host"]).0.mode,
            Some(Mode::Host)
        );
        assert_eq!(
            parse(&["-sessionname", &"x".repeat(60)])
                .0
                .session_name
                .unwrap()
                .len(),
            31
        );
    }

    #[test]
    fn multiplayer_launch_bad_values_are_logged_and_leave_valid_settings() {
        for args in [
            vec!["-port", "0"],
            vec!["-port", "65536"],
            vec!["-port", "bad"],
            vec!["-port", "-1"],
            vec!["-join", "bad"],
            vec!["-join", "127.0.0.1:2500"],
            vec!["-sessionname", ""],
            vec!["-sessionname", "line\nbreak"],
            vec!["-sessionname", "🎲"],
            vec!["-join"],
            vec!["-sessionname"],
            vec!["-port"],
        ] {
            let (options, log, _) = parse(&args);
            assert_eq!(options, Options::default(), "{args:?}");
            assert_eq!(log.len(), 1, "{args:?}");
            assert!(log[0].starts_with("Multiplayer: "));
        }
        let (options, log, _) = parse(&["-port", "2500", "-port", "bad", "-join", "-host"]);
        assert_eq!(options.port, 2500);
        assert_eq!(options.mode, Some(Mode::Host));
        assert_eq!(log.len(), 2);
    }

    #[test]
    fn multiplayer_launch_leaves_headless_long_options_to_the_existing_parser() {
        let (_, log, other) = parse(&["headless", "--host", "--join", "127.0.0.1:2300"]);
        assert!(log.is_empty());
        assert_eq!(other, ["headless", "--host", "--join", "127.0.0.1:2300"]);
    }

    #[test]
    fn multiplayer_launch_parses_spectate_and_password_options() {
        let (options, log, other) = parse(&["--spectate", "127.0.0.1", "--password", "secret-42"]);
        assert!(log.is_empty());
        assert!(other.is_empty());
        assert!(options.spectate);
        assert_eq!(options.mode, Some(Mode::Join("127.0.0.1".parse().unwrap())));
        assert_eq!(options.password.as_deref(), Some("secret-42"));

        let (options, log, _) = parse(&["-join", "127.0.0.1", "--spectate", "-password", "pw"]);
        assert!(log.is_empty());
        assert!(options.spectate);
        assert_eq!(options.mode, Some(Mode::Join("127.0.0.1".parse().unwrap())));
        assert_eq!(options.password.as_deref(), Some("pw"));

        // Invalid passwords (empty, control chars, too long) are logged and ignored.
        let long_pw = "x".repeat(MAX_PASSWORD_LEN + 1);
        for args in [
            vec!["--password"],
            vec!["--password", ""],
            vec!["--password", "bad\nline"],
            vec!["--password", long_pw.as_str()],
        ] {
            let (options, log, _) = parse(&args);
            assert_eq!(options.password, None, "{args:?}");
            assert_eq!(log.len(), 1, "{args:?}");
        }
    }
}
