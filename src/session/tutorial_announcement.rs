//! Synchronous native48dc40 delivery within auction and business completion.
use crate::{building_pool::GeometryBinding, level_script, level_startup, live_commands};
use std::cell::RefCell;

pub struct Bridge<'a, 'hooks, 'context, 'image> {
    pub scripts: &'a mut level_startup::Scripts,
    pub hooks: &'a RefCell<&'hooks mut super::Hooks>,
    pub context: &'a mut level_script::Context<'context, 'image>,
}
pub struct PartsBridge<'a, 'hooks, 'context, 'image> {
    pub runtime: &'a mut crate::lua4::Runtime,
    pub bindings: &'a mut level_script::Bindings,
    pub events: &'a mut crate::script_events::Events,
    pub hooks: &'a RefCell<&'hooks mut super::Hooks>,
    pub context: &'a mut level_script::Context<'context, 'image>,
}

struct Geometry<'a>(&'a mut dyn GeometryBinding);
impl GeometryBinding for Geometry<'_> {
    fn prepare(&mut self, slot: usize, record: &mut [u8; 0x394]) -> Result<(), String> {
        self.0.prepare(slot, record)
    }
    fn model_height(&mut self, handle: u32) -> Result<f32, String> {
        self.0.model_height(handle)
    }
    fn demolition_height(&mut self, handle: u32) -> Result<f32, String> {
        self.0.demolition_height(handle)
    }
}

impl Bridge<'_, '_, '_, '_> {
    fn dispatch_control(
        &mut self,
        control: u32,
        state: &mut level_script::State<'_>,
        geometry: &mut dyn GeometryBinding,
        utilities: &mut crate::economy::Utilities,
    ) -> Result<(), String> {
        PartsBridge {
            runtime: &mut self.scripts.runtime,
            bindings: &mut self.scripts.bindings,
            events: &mut self.scripts.events,
            hooks: self.hooks,
            context: self.context,
        }
        .dispatch_control(control, state, geometry, utilities)
    }
}
impl PartsBridge<'_, '_, '_, '_> {
    fn dispatch_control(
        &mut self,
        control: u32,
        state: &mut level_script::State<'_>,
        geometry: &mut dyn GeometryBinding,
        utilities: &mut crate::economy::Utilities,
    ) -> Result<(), String> {
        let mut hooks = self.hooks.borrow_mut();
        self.context.update_clock(state.clock);
        let mut geometry = Geometry(geometry);
        std::mem::swap(utilities, &mut hooks.utilities);
        // The VM follows 0x4db6b0 -> 0x429d50 synchronously: dismissing a
        // prompt already invokes its continuation and unlinks the old head.
        // Replaying that continuation here would increment Game.Pause twice
        // during announcement61, leaving one reason after Continue unpauses.
        let result = level_startup::Scripts::dispatch_catch_event_parts(
            self.runtime,
            self.bindings,
            self.events,
            ("TutorialEvent", control as i32),
            state,
            self.context,
            &mut geometry,
            &mut **hooks,
        )
        .map(|_| ());
        self.context.update_clock(state.clock);
        std::mem::swap(utilities, &mut hooks.utilities);
        result
    }
}

impl live_commands::TutorialAnnouncement for PartsBridge<'_, '_, '_, '_> {
    fn start(
        &mut self,
        state: &mut level_script::State<'_>,
        _presentation: &crate::ai_messages::offers::auction::admission::Presentation,
        geometry: &mut dyn GeometryBinding,
        utilities: &mut crate::economy::Utilities,
    ) -> Result<(), String> {
        self.dispatch_control(61, state, geometry, utilities)
    }
    fn control(
        &mut self,
        control: u32,
        state: &mut level_script::State<'_>,
        geometry: &mut dyn GeometryBinding,
        utilities: &mut crate::economy::Utilities,
    ) -> Result<(), String> {
        self.dispatch_control(control, state, geometry, utilities)
    }
}

impl live_commands::TutorialAnnouncement for Bridge<'_, '_, '_, '_> {
    fn start(
        &mut self,
        state: &mut level_script::State<'_>,
        _presentation: &crate::ai_messages::offers::auction::admission::Presentation,
        geometry: &mut dyn GeometryBinding,
        utilities: &mut crate::economy::Utilities,
    ) -> Result<(), String> {
        self.dispatch_control(61, state, geometry, utilities)
    }
    fn control(
        &mut self,
        control: u32,
        state: &mut level_script::State<'_>,
        geometry: &mut dyn GeometryBinding,
        utilities: &mut crate::economy::Utilities,
    ) -> Result<(), String> {
        self.dispatch_control(control, state, geometry, utilities)
    }
}
