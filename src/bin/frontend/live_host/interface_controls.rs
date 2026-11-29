//! Authoritative host consumer for Interface input gates.
use super::*;

impl Host {
    pub(super) fn apply_tutorial_controls(
        &mut self,
        command: &level_script::Command,
        arguments: &[Value],
    ) -> Result<(), String> {
        if let Some(process) = &self.process_runtime {
            apply_source_picking_command(process, command, arguments)?;
        }
        match command {
            level_script::Command::TutorialDisableAllControls => {
                self.tutorial_controls.all_disabled = true;
                self.tutorial_enabled_controls.clear();
            }
            level_script::Command::TutorialEnableAllControls => {
                // 4db800 -> 48dd00 clears disabled bits throughout the UI tree.
                // 48dc10 initializes its 106-slot control map. Callback-only
                // 88/99 and property-rights91 are not registered control nodes.
                self.tutorial_controls.all_disabled = false;
                self.tutorial_enabled_controls
                    .extend((0..106).filter(|id| !matches!(id, 88 | 91 | 99)));
            }
            level_script::Command::TutorialDisableAllPicking => {
                self.tutorial_controls.picking_disabled = true;
            }
            level_script::Command::TutorialEnableAllPicking => {
                self.tutorial_controls.picking_disabled = false;
            }
            level_script::Command::TutorialDisableCameraControl => {
                self.tutorial_controls.camera_disabled = true;
            }
            level_script::Command::TutorialEnableCameraControl => {
                // 4dba60 writes only 920889; 920888 remains a separate gate.
                self.tutorial_controls.camera_disabled = false;
            }
            level_script::Command::TutorialEnableControl
            | level_script::Command::TutorialEnableControlAndChildren
            | level_script::Command::TutorialDisableControl => {
                if let [Value::Number(value)] = arguments {
                    let id = *value as u32;
                    if matches!(
                        command,
                        level_script::Command::TutorialEnableControl
                            | level_script::Command::TutorialEnableControlAndChildren
                    ) {
                        self.tutorial_enabled_controls.insert(id);
                        // Native4db910/48dd60 recursively enables descendants.
                        // The retained owned-business group30 contains hyperlink6.
                        if matches!(id, 30 | 32)
                            && matches!(
                                command,
                                level_script::Command::TutorialEnableControlAndChildren
                            )
                        {
                            self.tutorial_enabled_controls.insert(6);
                        }
                        if id == 104
                            && matches!(
                                command,
                                level_script::Command::TutorialEnableControlAndChildren
                            )
                        {
                            // Native420f20..4228e9 publishes these same-manager
                            // descendants before publishing manager104. Internal
                            // callbacks88/99 and property-rights91 are not nodes.
                            self.tutorial_enabled_controls.extend([
                                86, 87, 89, 90, 92, 93, 94, 95, 96, 97, 98, 100, 101, 102,
                            ]);
                        }
                    } else {
                        self.tutorial_enabled_controls.remove(&id);
                        if matches!(id, 30 | 32) {
                            self.tutorial_enabled_controls.remove(&6);
                        }
                    }
                } else {
                    return Err("Tutorial control identifier changed".into());
                }
            }
            _ => (),
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "interface_control_tests.rs"]
mod tests;
