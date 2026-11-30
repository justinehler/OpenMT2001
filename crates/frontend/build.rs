use std::{env, path::PathBuf, process::Command};

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    for variable in ["OPENMT_VERSION", "OPENMT_COMMIT"] {
        println!("cargo:rerun-if-env-changed={variable}");
    }
    // Track both detached HEADs and symbolic refs, including linked worktrees.
    for name in [
        Some("HEAD".to_owned()),
        git(&["symbolic-ref", "-q", "HEAD"]),
        Some("packed-refs".to_owned()),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(path) = git(&["rev-parse", "--git-path", &name]) {
            let path = PathBuf::from(path);
            if path.exists() {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }
    let version =
        env::var("OPENMT_VERSION").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_owned());
    let commit = env::var("OPENMT_COMMIT")
        .ok()
        .or_else(|| git(&["rev-parse", "HEAD"]))
        .unwrap_or_else(|| "unknown".to_owned());
    println!("cargo:rustc-env=OPENMT_BUILD_VERSION={version}");
    println!("cargo:rustc-env=OPENMT_BUILD_COMMIT={commit}");
}
