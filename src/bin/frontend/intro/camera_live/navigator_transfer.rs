//! Transfer the existing bound F owner. No constructor, catalog load or bind replay.
use super::{typed_panel::*, *};
pub trait Host {
    fn track_hover(&mut self, bounds: [f32; 4], position: [f32; 2]) -> Result<(i32, bool), String>;
    fn secondary_open(&mut self) -> Result<bool, String>;
    /// Selects both descriptors, clears building selection, focuses the camera,
    /// notifies layout and switches/shows the real toolbar in source order.
    fn select_group(&mut self, group: i32) -> Result<(), String>;
}
pub struct Navigator {
    pub owner: PanelOwner,
    pub primitive: super::super::Panel,
    pub bounds: [f32; 4],
    pub second: [f32; 4],
    pub backing: [f32; 4],
    pub enabled: u8,
    pub hovered_group: i32,
    pub hovering: u8,
    failed: bool,
}
impl Navigator {
    fn take(primitives: &mut Primitives) -> Result<Self, String> {
        let p = registration::PRIMARY
            .iter()
            .find(|e| e.id == PanelId::F)
            .unwrap()
            .object;
        let rect = |at| -> Result<[f32; 4], String> {
            Ok([
                primitives.cells().float(p + at)?,
                primitives.cells().float(p + at + 4)?,
                primitives.cells().float(p + at + 8)?,
                primitives.cells().float(p + at + 12)?,
            ])
        };
        let bounds = rect(0x15c8)?;
        let second = rect(0x15e4)?;
        let backing = rect(0x15f8)?;
        let enabled = primitives.cells().byte(p + 0x15e0)?;
        let hovered_group = primitives.cells().word(p + 0x15c0)? as i32;
        let hovering = primitives.cells().byte(p + 0x15c4)?;
        let (owner, primitive) = PanelOwner::take_bound(primitives, PanelId::F)?;
        Ok(Self {
            owner,
            primitive,
            bounds,
            second,
            backing,
            enabled,
            hovered_group,
            hovering,
            failed: false,
        })
    }
    fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Navigator failed; no replay".into());
        }
        self.owner.require_registered()
    }
    pub fn show(&mut self) -> Result<(), String> {
        self.ready()?;
        self.owner.show()?;
        Ok(())
    }
    pub fn hide(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        self.ready()?;
        self.owner.hide(group)?;
        Ok(())
    }
    /// Specialized clear-selection slot is inherited RET. Layout cannot replay.
    pub fn reset(&mut self) -> Result<(), String> {
        self.ready()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    pub fn event(&mut self, code: u32, parameter: u32, host: &mut impl Host) -> Result<(), String> {
        self.ready()?;
        let result = self.event_inner(code, parameter, host);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    fn event_inner(
        &mut self,
        code: u32,
        parameter: u32,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.owner.panel.disabled1d == 0 {
            let (hovered, hovering) = host.track_hover(self.bounds, self.owner.panel.position)?;
            self.hovered_group = hovered;
            self.hovering = u8::from(hovering);
        }
        match code {
            4 => self.enabled = 1,
            12 if parameter == 0 => self.enabled = 1,
            5 => {
                if !host.secondary_open()? && self.enabled != 0 && self.hovered_group >= 0 {
                    host.select_group(self.hovered_group)?;
                }
            }
            3 | 6 => self.enabled = 0,
            _ => (),
        }
        Ok(())
    }
}
impl Primary {
    /// Retain the actual asset-load owner before either A or F registration.
    /// The fresh catalog's unused A/F copies are retired, never rebound.
    pub fn adopt_navigator(&mut self, slot: &mut Option<Primitives>) -> Result<(), String> {
        if self.phase == Phase::Failed || self.retained.is_some() || self.navigator.is_some() {
            return Err("Existing primitive owner cannot replay".into());
        }
        let p = slot.as_ref().ok_or("Existing primitive owner absent")?;
        if !Arc::ptr_eq(&p.data, &self.builder.data) {
            return Err("Existing panels require SAME construction data".into());
        }
        for id in p.resources.models.keys() {
            if !matches!(id, PanelId::A | PanelId::F) {
                return Err("Unexpected existing Primary model".into());
            }
            let expected = self.builder.resources.model(*id)?;
            let actual = p.resources.model(*id)?;
            if expected.source != actual.source || expected.definition != actual.definition {
                return Err("Existing model differs from prepared Primary catalog".into());
            }
        }
        if p.main_phase() == MainPhase::Failed {
            return Err("Existing Main construction failed".into());
        }
        // Take only after all read-only provenance checks. A remains in SAME owner.
        self.retained = slot.take();
        let result = (|| {
            self.navigator = Some(Navigator::take(self.retained.as_mut().unwrap())?);
            for id in self.retained.as_ref().unwrap().resources.models.keys() {
                self.builder.resources.models.remove(id);
                self.builder.resources.descriptors.remove(id);
            }
            Ok(())
        })();
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn register_navigator(&mut self) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let mut navigator = self.navigator.take().ok_or("Navigator not transferred")?;
        let result = self.register_panel(&mut navigator.owner);
        self.navigator = Some(navigator);
        result
    }
    pub fn navigator(&self) -> Option<&Navigator> {
        self.navigator.as_ref()
    }
    pub fn show_navigator(&mut self) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        self.navigator.as_mut().ok_or("Navigator absent")?.show()
    }
    pub fn hide_navigator(&mut self) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        self.navigator
            .as_mut()
            .ok_or("Navigator absent")?
            .hide(self.group.as_mut().ok_or("Primary absent")?)
    }
}
#[cfg(test)]
#[path = "navigator_transfer_tests.rs"]
mod tests;
