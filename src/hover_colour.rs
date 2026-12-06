//! Descriptor hover colour, sampled by rendering and stepped only by 4ba4d0.
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DescriptorId {
    pub kind: u16,
    pub id: usize,
}
pub fn property(id: usize) -> DescriptorId {
    DescriptorId { kind: 4, id }
}
#[derive(Default, Debug)]
struct State {
    candidate: Option<DescriptorId>,
    previous: Option<DescriptorId>,
    counter: u32,
    output: Option<(DescriptorId, u32)>,
}
/// 4c2ed1–4c2eee: the two peak samples are both 255, not a 512-step sine.
fn factor(counter: u32) -> u32 {
    let phase = counter & 511;
    128 + if phase > 255 { 511 - phase } else { phase }
}

/// 4c2ef6–4c2f4b: truncate each scaled base byte, saturate RGB, retain alpha.
pub fn colour(base: u32, factor: u32) -> u32 {
    [0, 8, 16]
        .into_iter()
        .fold(base & 0xff000000, |out, shift| {
            out | ((((base >> shift) & 255) * factor / 256).min(255) << shift)
        })
}

impl State {
    fn property_colours(&self, mut base: [u32; 52]) -> [u32; 52] {
        if let Some((DescriptorId { kind: 4, id }, factor)) = self.output
            && let Some(value) = base.get_mut(id)
        {
            *value = colour(*value, factor);
        }
        base
    }
    pub fn tick(
        &mut self,
        sequence: bool,
        enabled: bool,
        mode: i32,
        ui: bool,
        selected: Option<DescriptorId>,
    ) {
        if self.begin(sequence, enabled, mode) && !ui {
            self.finish(self.candidate, selected);
        }
    }
    fn begin(&mut self, sequence: bool, enabled: bool, mode: i32) -> bool {
        // 4ba4d0 / 4c2baa–4c2bbb skip even restoration.
        if sequence || !enabled || mode == 4 {
            return false;
        }
        self.output = None;
        if self.previous.is_none() {
            self.counter = 255;
        }
        true
    }
    fn finish(&mut self, candidate: Option<DescriptorId>, selected: Option<DescriptorId>) {
        self.output = candidate
            .filter(|id| Some(*id) != selected)
            .map(|id| (id, factor(self.counter)));
        self.previous = candidate;
        self.counter = self.counter.wrapping_add(40);
    }
}
/// A single clock is shared by the Host and its attached inspection view.
/// Publishing a render pick cannot advance it; only the original timer does.
#[derive(Clone, Default, Debug)]
pub struct Handle(Arc<Mutex<Shared>>);
#[derive(Default, Debug)]
struct Shared {
    state: State,
    selected: Option<DescriptorId>,
    mode: i32,
    ui: bool,
}
impl PartialEq for Handle {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Handle {
    pub fn publish(
        &self,
        candidate: Option<DescriptorId>,
        selected: Option<DescriptorId>,
        mode: i32,
        ui: bool,
    ) -> Result<(), String> {
        let mut shared = self.0.lock().map_err(|_| "Hover colour state poisoned")?;
        shared.state.candidate = candidate;
        shared.selected = selected;
        shared.mode = mode;
        shared.ui = ui;
        Ok(())
    }
    pub fn tick(&self, sequence: bool, enabled: bool) -> Result<(), String> {
        let mut shared = self.0.lock().map_err(|_| "Hover colour state poisoned")?;
        let (mode, ui, selected) = (shared.mode, shared.ui, shared.selected);
        shared.state.tick(sequence, enabled, mode, ui, selected);
        Ok(())
    }
    /// Restore before UI occupancy or a fallible live descriptor query.
    pub fn begin_controller(
        &self,
        sequence: bool,
        enabled: bool,
        mode: i32,
    ) -> Result<bool, String> {
        Ok(self
            .0
            .lock()
            .map_err(|_| "Hover colour state poisoned")?
            .state
            .begin(sequence, enabled, mode))
    }
    /// Complete only the admitted controller's scan/footer, never a render.
    pub fn finish_controller(
        &self,
        candidate: Option<DescriptorId>,
        selected: Option<DescriptorId>,
    ) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|_| "Hover colour state poisoned")?
            .state
            .finish(candidate, selected);
        Ok(())
    }
    pub fn property_colours(&self, base: [u32; 52]) -> Result<[u32; 52], String> {
        Ok(self
            .0
            .lock()
            .map_err(|_| "Hover colour state poisoned")?
            .state
            .property_colours(base))
    }
    pub fn output(&self) -> Result<Option<(DescriptorId, u32)>, String> {
        Ok(self
            .0
            .lock()
            .map_err(|_| "Hover colour state poisoned")?
            .state
            .output)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn step(s: &mut State) {
        s.tick(false, true, 0, false, None);
    }
    #[test]
    fn first_thirty_controller_calls_use_original_triangle() {
        let mut s = State {
            candidate: Some(property(1)),
            ..Default::default()
        };
        let expected = [
            383, 344, 304, 264, 224, 184, 144, 151, 191, 231, 271, 311, 351, 376, 336, 296, 256,
            216, 176, 136, 159, 199, 239, 279, 319, 359, 368, 328, 288, 248,
        ];
        for f in expected {
            step(&mut s);
            assert_eq!(s.output, Some((property(1), f)));
        }
        assert_eq!(factor(255), 383);
        assert_eq!(factor(256), 383);
        assert_eq!(colour(0x7fffa503, 383), 0x7ffff604);
    }
    #[test]
    fn committed_property_including_related_building_does_not_pulse() {
        let mut s = State {
            candidate: Some(property(1)),
            ..Default::default()
        };
        s.tick(false, true, 0, false, Some(property(1)));
        assert_eq!(s.output, None);
    }
    #[test]
    fn leave_change_and_ui_restore_before_next_target() {
        let mut s = State {
            candidate: Some(property(1)),
            ..Default::default()
        };
        step(&mut s);
        s.candidate = Some(property(2));
        step(&mut s);
        assert_eq!(s.output, Some((property(2), 344)));
        let colours = s.property_colours([0x7f123456; 52]);
        assert_eq!(colours[1], 0x7f123456, "old target restores its exact base");
        assert_ne!(colours[2], colours[1]);
        let counter = s.counter;
        s.tick(false, true, 0, true, None);
        assert_eq!(s.output, None);
        assert_eq!(s.property_colours([0x7f123456; 52]), [0x7f123456; 52]);
        assert_eq!(s.counter, counter);
        assert_eq!(s.previous, Some(property(2)));
        s.candidate = None;
        step(&mut s);
        assert_eq!(s.output, None);
        assert_eq!(s.previous, None);
        s.candidate = Some(property(3));
        step(&mut s);
        assert_eq!(s.output, Some((property(3), 383)));
    }
    #[test]
    fn gates_preserve_colour_counter_and_previous_even_over_ui() {
        let mut s = State {
            candidate: Some(property(1)),
            ..Default::default()
        };
        step(&mut s);
        s.candidate = None;
        for (sequence, enabled, mode) in [(true, true, 0), (false, false, 0), (false, true, 4)] {
            s.tick(sequence, enabled, mode, true, None);
            assert_eq!(s.output, Some((property(1), 383)));
            assert_eq!(s.previous, Some(property(1)));
            assert_eq!(s.counter, 295);
        }
    }
    #[test]
    fn render_frames_do_not_advance_colour() {
        let mut s = State {
            candidate: Some(property(1)),
            ..Default::default()
        };
        let mut tasks = vec![crate::timers::startup_tasks([0; 20])[1]];
        let mut calls = 0;
        for frame in 0..60 {
            crate::timers::dispatch(&mut tasks, [16, 17, 17][frame % 3], |_, address, _| {
                assert_eq!(address, 0x4ba4d0);
                step(&mut s);
                calls += 1;
                Ok(())
            })
            .unwrap();
        }
        assert_eq!(calls, 10);
        assert_eq!(s.counter, 655);
    }
}

#[cfg(test)]
mod shared_tests {
    use super::*;
    #[test]
    fn render_publications_share_the_host_clock_without_advancing_it() {
        let host = Handle::default();
        let view = host.clone();
        for _ in 0..60 {
            view.publish(Some(property(1)), None, 0, false).unwrap();
        }
        assert_eq!(host.output().unwrap(), None);
        host.tick(false, true).unwrap();
        assert_eq!(view.output().unwrap(), Some((property(1), 383)));
        view.publish(Some(property(2)), None, 0, true).unwrap();
        host.tick(false, true).unwrap();
        assert_eq!(view.output().unwrap(), None);
        view.publish(Some(property(2)), None, 0, false).unwrap();
        host.tick(false, true).unwrap();
        assert_eq!(view.output().unwrap(), Some((property(2), 344)));
    }
}
