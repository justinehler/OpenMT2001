fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target = std::env::var("TARGET").unwrap();
    if target.contains("linux") && std::env::var_os("CARGO_FEATURE_NATIVE").is_some() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for path in ["packaging/linux/icon.py", "packaging/macos_app.py"] {
            println!("cargo:rerun-if-changed={}", root.join(path).display());
        }
        let output =
            std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("openmt2001.png");
        let status = std::process::Command::new("python3")
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .arg(root.join("packaging/linux/icon.py"))
            .arg(output)
            .status()
            .expect("Python 3 is required to generate the Linux application icon");
        assert!(status.success(), "Linux application icon generation failed");
    }
    if target.ends_with("windows-msvc") && std::env::var_os("CARGO_FEATURE_NATIVE").is_some() {
        // DX12 pipeline creation and the retained intro handoff exceed the
        // Windows 1 MiB main-thread reserve in a debug executable.
        println!("cargo:rustc-link-arg-bin=game=/STACK:16777216");
    }
}
