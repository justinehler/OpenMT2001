use super::*;
use openmt2001::{level_script::interface_controls as bindings, lua4::Runtime};

fn execute(host: &mut Host, source: &[u8]) {
    let mut vm = Runtime::new().unwrap();
    bindings::register(&mut vm).unwrap();
    vm.execute(
        "Interface table",
        b"Interface={}",
        &mut |_, _| unreachable!(),
    )
    .unwrap();
    for (member, global) in [
        ("DisableAllControls", "TutorialDisableAllControls"),
        ("EnableAllControls", "TutorialEnableAllControls"),
        ("DisableCameraControl", "TutorialDisableCameraControl"),
        ("EnableCameraControl", "TutorialEnableCameraControl"),
        ("DisableAll3DPicking", "TutorialDisableAllPicking"),
        ("EnableAll3DPicking", "TutorialEnableAllPicking"),
        ("EnableControl", "TutorialEnableControl"),
        ("DisableControl", "TutorialDisableControl"),
        (
            "EnableControlAndChildren",
            "TutorialEnableControlAndChildren",
        ),
    ] {
        vm.alias_function("Interface", member, global).unwrap();
    }
    // Exercise the registered Lua closures and the same Host consumer used by
    // collect_script_prompts. No Session assets, display or event loop needed.
    vm.execute("authored Interface gates", source, &mut |id, args| {
        let command = bindings::command(id).unwrap_or_else(|| match id {
            726 => level_script::Command::TutorialEnableControl,
            727 => level_script::Command::TutorialDisableControl,
            735 => level_script::Command::TutorialEnableControlAndChildren,
            _ => panic!("unexpected callback {id}"),
        });
        host.apply_tutorial_controls(&command, args)?;
        Ok(None)
    })
    .unwrap();
}

#[test]
fn disable_then_enable_all_restores_host_input_and_clears_individual_disables() {
    let mut host = Host::new([0.; 3]);
    execute(&mut host, b"Interface.DisableAllControls()");
    assert!(host.tutorial_controls.all_disabled);
    assert!(host.tutorial_enabled_controls.is_empty());
    execute(
        &mut host,
        b"Interface.EnableControl(14); Interface.DisableControl(14)",
    );
    assert!(!host.tutorial_enabled_controls.contains(&14));
    execute(&mut host, b"Interface.EnableAllControls({})");
    assert!(
        !host.tutorial_controls.all_disabled,
        "mouse/keyboard host gate reopened"
    );
    assert!(host.tutorial_enabled_controls.contains(&14));
    assert!(host.tutorial_enabled_controls.contains(&103));
    execute(&mut host, b"Interface.DisableControl(14)");
    assert!(!host.tutorial_enabled_controls.contains(&14));
    assert!(host.tutorial_enabled_controls.contains(&103));
    execute(
        &mut host,
        b"Interface.DisableAllControls(); Interface.EnableControlAndChildren(104)",
    );
    assert!(host.tutorial_controls.all_disabled);
    assert!(host.tutorial_enabled_controls.contains(&104));
    assert!(host.tutorial_enabled_controls.contains(&86));
    for id in [88, 91, 99] {
        assert!(!host.tutorial_enabled_controls.contains(&id));
    }
}

#[test]
fn camera_enable_restores_process_flag_without_reopening_other_input_gates() {
    let process = process_runtime::test_fixture();
    let mut host = Host::new([0.; 3]);
    host.process_runtime = Some(process.clone());
    execute(&mut host,b"Interface.DisableAllControls(); Interface.DisableAll3DPicking(); Interface.DisableCameraControl()");
    assert!(host.tutorial_controls.camera_disabled);
    let disabled = process.picking_projection().unwrap();
    assert_eq!((disabled.common, disabled.camera), (0, 0));
    execute(&mut host, b"Interface.EnableCameraControl({})");
    assert!(!host.tutorial_controls.camera_disabled);
    assert!(host.tutorial_controls.all_disabled);
    assert!(host.tutorial_controls.picking_disabled);
    let enabled = process.picking_projection().unwrap();
    assert_eq!(enabled.camera, 1);
    assert_eq!(enabled.common, disabled.common);
    assert_eq!(
        (
            enabled.block,
            enabled.block_id,
            enabled.building,
            enabled.building_id
        ),
        (
            disabled.block,
            disabled.block_id,
            disabled.building,
            disabled.building_id
        )
    );
    execute(
        &mut host,
        b"Interface.EnableAllControls(); Interface.DisableCameraControl()",
    );
    assert!(!host.tutorial_controls.all_disabled);
    assert!(host.tutorial_controls.camera_disabled);
    assert!(host.tutorial_controls.picking_disabled);
    execute(&mut host, b"Interface.EnableAll3DPicking()");
    assert!(!host.tutorial_controls.picking_disabled);
    assert!(host.tutorial_controls.camera_disabled);
    assert_eq!(process.picking_projection().unwrap().camera, 0);
}

#[test]
fn invalid_control_arguments_leave_host_controls_unchanged() {
    for method in [
        "EnableControl",
        "DisableControl",
        "EnableControlAndChildren",
    ] {
        for argument in ["", "nil", "{}", "'unknown'", "function() end"] {
            for zero_enabled in [false, true] {
                let mut host = Host::new([0.; 3]);
                host.tutorial_enabled_controls.insert(17);
                if zero_enabled {
                    host.tutorial_enabled_controls.insert(0);
                }
                let before = host.tutorial_enabled_controls.clone();
                execute(
                    &mut host,
                    format!("Interface.{method}({argument})").as_bytes(),
                );
                assert_eq!(
                    host.tutorial_enabled_controls, before,
                    "{method}({argument})"
                );
            }
        }
    }
}

#[test]
fn numeric_string_control_identifiers_reach_host() {
    let mut host = Host::new([0.; 3]);
    execute(
        &mut host,
        "Interface.EnableControl('17'); Interface.EnableControlAndChildren('32')".as_bytes(),
    );
    assert!(host.tutorial_enabled_controls.contains(&17));
    assert!(host.tutorial_enabled_controls.contains(&32));
    assert!(host.tutorial_enabled_controls.contains(&6));
    execute(&mut host, "Interface.DisableControl('17')".as_bytes());
    assert!(!host.tutorial_enabled_controls.contains(&17));
}
