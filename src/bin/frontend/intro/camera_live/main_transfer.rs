//! A containing binding/registration transfers the actual completed layout.
//! Lifecycle dispatch borrows the actual Product and requires controller hosts.
use super::super::super::main_construction::{CompletedMainLayout, NodeId};
use super::{typed_panel::*, *};
#[path = "main_toolbar_runtime.rs"]
mod runtime;
pub use runtime::{Controller, ControllerAction, Host, State};
pub struct Main {
    pub state: State,
    failed: bool,
    pub owner: PanelOwner,
    pub primitive: super::super::Panel,
    pub layout: CompletedMainLayout,
    /// One identity per actual root child, in the retained append order.
    pub children: Vec<(WidgetId, NodeId)>,
}
impl Main {
    pub fn show(&mut self, group: &mut PointerGroup, game_busy: bool) -> Result<(), String> {
        self.ready()?;
        if self.owner.begin_show()? {
            //41ed70 immediately calls the common hide when the game is idle.
            if !game_busy {
                self.owner.hide(group)?;
            }
            self.owner.finish_show();
        }
        Ok(())
    }
    ///41ed90 is RET; common transition and selected-root cleanup still apply.
    pub fn hide(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        self.ready()?;
        self.owner.hide(group)?;
        Ok(())
    }
}
impl Primary {
    /// Complete the native suffix only after Clock and the preceding layouts.
    /// Wrong companion, slot or phase rejects before moving the layout token.
    pub fn register_main(&mut self, slot: &mut Option<CompletedMainLayout>) -> Result<(), String> {
        if self.phase == Phase::Failed || self.main.is_some() {
            return Err("Main containing registration cannot replay".into());
        }
        let group = self.group.as_ref().ok_or("Primary absent")?;
        if registration::PRIMARY.get(group.links.len()).map(|e| e.id) != Some(PanelId::A) {
            return Err("Main requires the twelve preceding registrations including Clock".into());
        }
        let layout = slot.as_ref().ok_or("Completed Main layout absent")?;
        let primitives = self
            .retained
            .as_ref()
            .ok_or("Actual A/F primitive owner absent")?;
        layout.check_containing_binding(primitives)?;
        let state = State::take(primitives.cells())?;
        let mut children = Vec::new();
        for &id in &layout.node(layout.root())?.children {
            let node = layout.node(id)?;
            let key = node
                .number
                .ok_or("Main root child has no actual constructor key")?;
            children.push((
                WidgetId {
                    panel: PanelId::A,
                    kind: WidgetKind::PrimaryChild(key),
                },
                id,
            ));
        }
        let result = (|| {
            let primitives = self.retained.as_mut().unwrap();
            slot.as_mut()
                .unwrap()
                .finish_containing_binding(primitives)?;
            let (mut owner, primitive) = PanelOwner::take_bound(primitives, PanelId::A)?;
            owner.panel.children = children.iter().map(|&(widget, _)| widget).collect();
            self.main = Some(Main {
                state,
                failed: false,
                owner,
                primitive,
                layout: slot.take().unwrap(),
                children,
            });
            let mut main = self.main.take().unwrap();
            let result = self.register_panel(&mut main.owner).and_then(|()| {
                main.layout
                    .mark_containing_registered(self.retained.as_mut().unwrap())
            });
            self.main = Some(main);
            result
        })();
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn main(&self) -> Option<&Main> {
        self.main.as_ref()
    }
    pub fn show_main(&mut self, game_busy: bool) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self
            .main
            .as_mut()
            .ok_or("Main absent")?
            .show(self.group.as_mut().ok_or("Primary absent")?, game_busy);
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn hide_main(&mut self) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        self.main
            .as_mut()
            .ok_or("Main absent")?
            .hide(self.group.as_mut().ok_or("Primary absent")?)
    }
}
#[cfg(test)]
#[path = "main_transfer_tests.rs"]
mod tests;

impl Primary {
    pub fn reset_main(
        &mut self,
        images: &crate::intro::camera_live::process_images::Images,
        fonts: &mut Fonts,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self.main.as_mut().ok_or("Main absent")?.reset(
            self.retained
                .as_mut()
                .ok_or("Actual A/F resources absent")?,
            images,
            fonts,
            host,
        );
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn main_event(
        &mut self,
        code: u32,
        key: u32,
        detail: u32,
        images: &crate::intro::camera_live::process_images::Images,
        fonts: &mut Fonts,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self.main.as_mut().ok_or("Main absent")?.event(
            code,
            key,
            detail,
            self.retained
                .as_mut()
                .ok_or("Actual A/F resources absent")?,
            images,
            fonts,
            host,
        );
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
}
