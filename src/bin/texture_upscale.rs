//! Upscale only the player's own original textures into the local override cache.
use openmt2001::content_path::ContentPath as _;
use openmt2001::texture_upscale::{NOTICE, OriginalTextures, Scaler, export};
use std::{env, fs, path::PathBuf};

const USAGE: &str = "openmt-texture-upscale --assets DIR --executable FILE --scene-root DIR [--profile-dir DIR]
    [--scaler mmpx | --scaler lanczos --factor 2|4 | --external 'COMMAND {in} {out}' --factor N | --dump]

--assets is the extracted installer (Standard/roadtextures/).
--scene-root contains archive.DIR and archive.bin; --executable is v1.4 mc.exe.
The profile directory defaults to the game's per-user application data directory.
MMPX is the default (2x). Lanczos defaults to 2x. --dump exports originals (1x).
External commands run through the local shell; placeholders are quoted by the tool,
so leave {in} and {out} unquoted. Install the command and any models yourself.
No model weights are shipped or downloaded. Output: texture-overrides/<key>.png
and a tab-separated manifest.txt. Enable texture_overrides in the game to use it.";

struct Options {
    assets: PathBuf,
    executable: PathBuf,
    scene_root: PathBuf,
    profile: PathBuf,
    scaler: Scaler,
}

impl Options {
    fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut args = args.into_iter();
        let (mut assets, mut executable, mut scene_root, mut profile) = (None, None, None, None);
        let (mut scaler, mut external, mut factor, mut dump) = (None, None, None, false);
        while let Some(arg) = args.next() {
            if arg == "--dump" {
                dump = true;
                continue;
            }
            if !matches!(
                arg.as_str(),
                "--assets"
                    | "--executable"
                    | "--scene-root"
                    | "--profile-dir"
                    | "--scaler"
                    | "--external"
                    | "--factor"
            ) {
                return Err(format!("unknown option {arg}\n{USAGE}"));
            }
            let value = args
                .next()
                .filter(|v| !v.starts_with("--"))
                .ok_or_else(|| format!("{arg} requires a value"))?;
            match arg.as_str() {
                "--assets" => assets = Some(PathBuf::from(value)),
                "--executable" => executable = Some(PathBuf::from(value)),
                "--scene-root" => scene_root = Some(PathBuf::from(value)),
                "--profile-dir" => profile = Some(PathBuf::from(value)),
                "--scaler" => scaler = Some(value),
                "--external" => external = Some(value),
                "--factor" => {
                    factor = Some(
                        value
                            .parse::<u32>()
                            .map_err(|_| "--factor requires a positive integer")?,
                    )
                }
                _ => unreachable!(),
            }
        }
        if usize::from(scaler.is_some()) + usize::from(external.is_some()) + usize::from(dump) > 1 {
            return Err("choose only one of --scaler, --external and --dump".into());
        }
        let scaler = if dump {
            if factor.is_some() {
                return Err("--dump does not accept --factor".into());
            }
            Scaler::Dump
        } else if let Some(command) = external {
            Scaler::External {
                command,
                factor: factor.ok_or("--external requires --factor N")?,
            }
        } else {
            match scaler.as_deref().unwrap_or("mmpx") {
                "mmpx" => {
                    if factor.is_some_and(|n| n != 2) {
                        return Err("mmpx only supports --factor 2".into());
                    }
                    Scaler::Mmpx
                }
                "lanczos" => Scaler::Lanczos {
                    factor: factor.unwrap_or(2),
                },
                value => return Err(format!("unknown scaler {value}; choose mmpx or lanczos")),
            }
        };
        scaler.validate()?;
        Ok(Self {
            assets: assets.ok_or("--assets is required")?,
            executable: executable.ok_or("--executable is required")?,
            scene_root: scene_root.ok_or("--scene-root is required")?,
            profile: profile.unwrap_or_else(openmt2001::profile::default_directory),
            scaler,
        })
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args
        .iter()
        .any(|arg| matches!(arg.as_str(), "--help" | "-h"))
    {
        println!("{USAGE}\n\n{NOTICE}");
        return Ok(());
    }
    let options = Options::parse(args)?;
    println!("{NOTICE}");
    let read = |path: PathBuf| fs::read(&path).map_err(|e| format!("{}: {e}", path.display()));
    let executable = read(options.executable)?;
    let directory = read(options.scene_root.content_join("archive.DIR"))?;
    let archive = read(options.scene_root.content_join("archive.bin"))?;
    let count = export(
        &OriginalTextures {
            executable: &executable,
            directory: &directory,
            archive: &archive,
            assets: &options.assets,
        },
        &options.profile,
        &options.scaler,
    )?;
    println!(
        "Wrote {count} textures and manifest.txt to {}",
        options.profile.join("texture-overrides").display()
    );
    Ok(())
}

#[cfg(test)]
mod texture_upscale_cli_tests {
    use super::*;
    fn parse(extra: &[&str]) -> Result<Options, String> {
        Options::parse(
            [
                "--assets",
                "assets",
                "--scene-root",
                "scene",
                "--executable",
                "mc.exe",
            ]
            .into_iter()
            .chain(extra.iter().copied())
            .map(str::to_owned),
        )
    }
    #[test]
    fn validates_modes_and_factors_before_reading_files() {
        assert!(matches!(parse(&[]).unwrap().scaler, Scaler::Mmpx));
        assert!(matches!(parse(&["--dump"]).unwrap().scaler, Scaler::Dump));
        assert!(matches!(
            parse(&["--scaler", "lanczos", "--factor", "4"])
                .unwrap()
                .scaler,
            Scaler::Lanczos { factor: 4 }
        ));
        for args in [
            vec!["--scaler", "bad"],
            vec!["--factor", "0"],
            vec!["--factor", "4"],
            vec!["--scaler", "lanczos", "--factor", "3"],
            vec!["--dump", "--scaler", "mmpx"],
            vec!["--external", "tool {in} {out}"],
            vec!["--external", "tool", "--factor", "2"],
            vec!["--dump", "--factor", "2"],
            vec!["--profile-dir"],
            vec!["--unknown"],
        ] {
            assert!(parse(&args).is_err(), "{args:?}");
        }
    }
}
