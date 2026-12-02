//! Interface input gates from the 0x4dbc60 registration.
use super::{Command, Runtime};

pub fn register(vm: &mut Runtime) -> Result<(), String> {
    for (name, id) in [
        ("TutorialDisableAllControls", 720),
        ("TutorialDisableAllPicking", 721),
        ("TutorialDisableCameraControl", 722),
        ("TutorialEnableAllPicking", 746),
        ("TutorialEnableAllControls", 751),
        ("TutorialEnableCameraControl", 752),
    ] {
        // The native callbacks ignore all supplied arguments.
        vm.register_coerced(name, id, "")?;
    }
    for (name, id) in [
        ("TutorialEnableControl", 726),
        ("TutorialDisableControl", 727),
        ("TutorialEnableControlAndChildren", 735),
    ] {
        // 4db890/4db8d0/4db910 ignore nonnumeric identifiers.
        vm.register_coerced(name, id, "N")?;
    }
    Ok(())
}

pub fn command(id: u32) -> Option<Command> {
    Some(match id {
        720 => Command::TutorialDisableAllControls,
        721 => Command::TutorialDisableAllPicking,
        722 => Command::TutorialDisableCameraControl,
        746 => Command::TutorialEnableAllPicking,
        751 => Command::TutorialEnableAllControls,
        752 => Command::TutorialEnableCameraControl,
        _ => return None,
    })
}
