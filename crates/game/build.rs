fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target = std::env::var("TARGET").unwrap();
    if !target.contains("windows") || std::env::var_os("CARGO_FEATURE_NATIVE").is_none() {
        return;
    }
    let resources =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/windows");
    for file in ["OpenMT2001.rc", "OpenMT2001.ico", "OpenMT2001.manifest"] {
        println!("cargo:rerun-if-changed={}", resources.join(file).display());
    }
    let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let resource;
    let status;
    if target.ends_with("windows-msvc") {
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
        // Reuse the already locked cc crate's Windows SDK discovery. There is
        // no extra resource compiler crate or build-time Python requirement.
        let mut rc = cc::windows_registry::find_tool(&target, "rc.exe")
            .expect("Windows SDK rc.exe is required for the game icon and manifest")
            .to_command();
        resource = output.join("OpenMT2001.res");
        status = rc
            .current_dir(&resources)
            .arg("/nologo")
            .arg("/fo")
            .arg(&resource)
            .arg("OpenMT2001.rc")
            .status()
            .expect("run Windows SDK rc.exe");
        // Use the manifest already present as resource ID 1, not a second
        // linker-generated default manifest.
        println!("cargo:rustc-link-arg-bin=game=/MANIFEST:NO");
    } else {
        println!("cargo:rerun-if-env-changed=RC");
        let rc = std::env::var_os("RC").unwrap_or_else(|| {
            format!("{}-w64-mingw32-windres", target.split('-').next().unwrap()).into()
        });
        resource = output.join("OpenMT2001.o");
        status = std::process::Command::new(rc)
            .current_dir(&resources)
            .args(["-i", "OpenMT2001.rc", "-o"])
            .arg(&resource)
            .args(["-O", "coff"])
            .status()
            .expect("run MinGW windres (or set RC)");
    }
    assert!(status.success(), "compile Windows game resources: {status}");
    println!("cargo:rustc-link-arg-bin=game={}", resource.display());
}
