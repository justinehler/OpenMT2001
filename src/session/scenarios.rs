//! Audited nested sources used by the sixteen original campaign hubs.
use crate::lua4::Runtime;
use std::{collections::BTreeMap, io::Read, path::Path};

/// Map dependencies shared by campaign, local and validated connected starts.
fn map_sources() -> impl Iterator<Item = String> {
    [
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
    ]
    .into_iter()
    .map(|map| format!("MAPS/{map}.lua"))
}

pub fn register_maps(runtime: &mut Runtime, root: &Path) -> Result<(), String> {
    for relative in map_sources() {
        register_optional(runtime, root, &relative)?;
    }
    Ok(())
}

/// Reads the installed map dependencies into a connected start's snapshot.
/// Keys are lower-case, so peers agree however each of them spells its folders
/// and files. Absent helpers stay absent; a helper over the map source limit
/// refuses the start.
pub fn stage_maps(root: &Path, sources: &mut BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    let limit = u64::from(crate::skirmish_maps::MAX_SOURCE_LEN);
    for relative in map_sources() {
        let Some(path) = crate::campaign_store::original_path(root, &relative)? else {
            continue;
        };
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .and_then(|file| file.take(limit + 1).read_to_end(&mut bytes))
            .map_err(|e| format!("Missing connected content {relative}: {e}"))?;
        if bytes.len() as u64 > limit {
            return Err(format!(
                "Connected content exceeds the map source limit: {relative}"
            ));
        }
        sources.insert(relative.to_ascii_lowercase(), bytes);
    }
    Ok(())
}

/// Connected construction consumes only the content that passed validation.
pub fn register_staged_maps(
    runtime: &mut Runtime,
    sources: &BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    for relative in map_sources() {
        if let Some(bytes) = sources.get(&relative.to_ascii_lowercase()) {
            runtime.script_buffer(&format!("scripts/{relative}"), bytes)?;
        } else {
            missing_optional_notice();
        }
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
        missing_optional_notice();
        return Ok(());
    };
    let bytes = crate::stall::read(path, crate::stall_site!("scenario script file read"))
        .map_err(|e| format!("{relative}: {e}"))?;
    runtime.script_buffer(&format!("scripts/{relative}"), &bytes)
}

fn missing_optional_notice() {
    crate::content_notice::once(
        crate::content_notice::Feature::Scenarios,
        "Some optional scenario files are absent; only installed scenarios are available.",
    );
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

#[cfg(test)]
mod staged_tests {
    use super::*;

    #[test]
    fn staged_map_dependencies_are_buffered_without_filesystem_access() {
        let sources = BTreeMap::from([
            ("maps/tempmap.lua".into(), b"staged_map_value = 73".to_vec()),
            (
                "maps/not_registered.lua".into(),
                b"staged_map_value = 99".to_vec(),
            ),
        ]);
        let mut runtime = Runtime::new().unwrap();
        runtime.register_script_loader("C_RunScript").unwrap();
        register_staged_maps(&mut runtime, &sources).unwrap();
        drop(sources);
        runtime
            .execute(
                "staged map",
                b"C_RunScript('scripts/maps/tempmap.lua')",
                &mut |_, _| unreachable!(),
            )
            .unwrap();
        assert_eq!(runtime.number("staged_map_value").unwrap(), Some(73.));
        runtime
            .execute(
                "unregistered map",
                b"C_RunScript('scripts/maps/not_registered.lua')",
                &mut |_, _| unreachable!(),
            )
            .unwrap();
        assert_eq!(runtime.number("staged_map_value").unwrap(), Some(73.));
        assert_eq!(runtime.warnings().count, 1);
    }

    #[test]
    fn staged_map_keys_ignore_local_spelling_and_oversized_helpers_are_refused() {
        let scratch = crate::fixtures::ScratchDirectory::new("STAGED_MAP_SOURCES");
        let maps = scratch.0.join("Maps");
        std::fs::create_dir(&maps).unwrap();
        let helper = maps.join("TempMap.LUA");
        std::fs::write(&helper, b"spelled = 1").unwrap();
        let mut sources = BTreeMap::new();
        stage_maps(&scratch.0, &mut sources).unwrap();
        assert_eq!(
            sources,
            BTreeMap::from([("maps/tempmap.lua".to_owned(), b"spelled = 1".to_vec())])
        );

        let limit = crate::skirmish_maps::MAX_SOURCE_LEN as usize;
        std::fs::write(&helper, vec![b' '; limit]).unwrap();
        stage_maps(&scratch.0, &mut sources).unwrap();
        assert_eq!(sources["maps/tempmap.lua"].len(), limit);
        std::fs::write(&helper, vec![b' '; limit + 1]).unwrap();
        let error = stage_maps(&scratch.0, &mut BTreeMap::new()).unwrap_err();
        assert!(error.contains("map source limit"), "{error}");
    }
}
