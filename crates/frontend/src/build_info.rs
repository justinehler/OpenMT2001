//! Engine provenance belongs in the host's log/title bar, never in game pixels.
pub const VERSION: &str = env!("OPENMT_BUILD_VERSION");
pub const COMMIT: &str = env!("OPENMT_BUILD_COMMIT");

pub fn startup_line() -> String {
    format!("OpenMT2001 {VERSION} (commit {COMMIT})")
}

pub fn window_title(title: &str) -> String {
    title_with_identity(title, VERSION, COMMIT)
}

fn title_with_identity(title: &str, version: &str, commit: &str) -> String {
    let short: String = commit.chars().take(7).collect();
    let detail = title.strip_prefix("OpenMT2001").unwrap_or(title);
    format!("OpenMT2001 {version} ({short}){detail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_identity_survives_host_title_transitions() {
        for title in [
            "OpenMT2001",
            "OpenMT2001 - main menu",
            "OpenMT2001 - running city",
        ] {
            let result = title_with_identity(title, "1.2.3", "0123456789abcdef");
            assert!(result.starts_with("OpenMT2001 1.2.3 (0123456)"));
            assert!(result.ends_with(title.strip_prefix("OpenMT2001").unwrap()));
        }
    }

    #[test]
    fn log_keeps_full_commit_and_unknown_source_builds_are_supported() {
        assert_eq!(
            startup_line(),
            format!("OpenMT2001 {VERSION} (commit {COMMIT})")
        );
        assert_eq!(
            title_with_identity("OpenMT2001", "0.1.0", "unknown"),
            "OpenMT2001 0.1.0 (unknown)"
        );
    }
}
