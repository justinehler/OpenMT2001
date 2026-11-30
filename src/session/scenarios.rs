//! Audited nested sources used by the sixteen original campaign hubs.
use crate::lua4::Runtime;
use std::path::Path;

pub fn register_maps(runtime: &mut Runtime, root: &Path) -> Result<(), String> {
    for map in [
        "tempmap",
        "apartmentrim",
        "apartments2",
        "parkfiller",
        "goodsparsemap",
        "goodspread",
        "sparsemap",
        "cheapbuiltmap",
        "mapbuiltupmore",
        "mapbuiltup",
        "developedmap",
        "cheapbuiltbigmap",
        "monopolymap",
        "shoppingmap",
    ] {
        let relative = format!("MAPS/{map}.lua");
        register_optional(runtime, root, &relative)?;
    }
    Ok(())
}
pub fn register_sources(runtime: &mut Runtime, root: &Path) -> Result<(), String> {
    register_maps(runtime, root)?;
    // Scenario5 reuses3 and7 reuses6. The unused5/7 preferences are not loaded.
    for scenario in [1, 2, 3, 4, 6, 8, 9, 10, 11, 12, 13, 14, 15, 16] {
        let relative = format!("SCENARIO{scenario}/initialpref.lua");
        register_optional(runtime, root, &relative)?;
    }
    // Original Tutorial 3's initializer explicitly reuses Tutorial 1's
    // supplied ownership/population preferences.
    for tutorial_preferences in [
        "TUTORIAL1/initialpref.lua",
        "TUTORIAL4/initialpref.lua",
        "TUTORIAL8/initialpref.lua",
        "TUTORIAL9/initialpref.lua",
        "TUTORIAL12/initialpref.lua",
    ] {
        register_optional(runtime, root, tutorial_preferences)?;
    }
    Ok(())
}

// A file used by a different scenario is optional at registration time. If the
// chosen hub actually includes it, the VM still reports its missing input.
fn register_optional(runtime: &mut Runtime, root: &Path, relative: &str) -> Result<(), String> {
    let Some(path) = crate::campaign_store::original_path(root, relative)? else {
        crate::content_notice::once(
            crate::content_notice::Feature::Scenarios,
            "Some optional scenario files are absent; only installed scenarios are available.",
        );
        return Ok(());
    };
    let bytes = crate::stall::read(path, crate::stall_site!("scenario script file read"))
        .map_err(|e| format!("{relative}: {e}"))?;
    runtime.script_buffer(&format!("scripts/{relative}"), &bytes)
}

#[cfg(test)]
mod older_content_tests {
    use super::*;
    #[test]
    fn older_content_absent_unselected_files_do_not_prevent_registration() {
        let scratch = crate::fixtures::ScratchDirectory::new("OLDER_SCRIPT_SOURCES");
        let mut runtime = Runtime::new().unwrap();
        runtime.register_script_loader("C_RunScript").unwrap();
        register_sources(&mut runtime, &scratch.0).unwrap();
        runtime
            .execute(
                "selected missing source",
                b"C_RunScript('scripts/maps/tempmap.lua')",
                &mut |_, _| unreachable!(),
            )
            .unwrap();
        assert_eq!(runtime.warnings().count, 1);
    }
}
