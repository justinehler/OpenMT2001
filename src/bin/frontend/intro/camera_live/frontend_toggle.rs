//! Retained image trigger and its two source-owned peer links.
use super::super::ui_graph::WidgetId;
use openmt2001::gameplay_values::panels as values;
pub trait Events {
    fn click_sound(&mut self) -> Result<(), String>;
    fn clear_peer(&mut self, id: WidgetId) -> Result<(), String>;
    fn message(&mut self, code: u32, key: u32, detail: u32) -> Result<(), String>;
}
pub struct Toggle {
    pub id: WidgetId,
    pub source_key: u32,
    pub bounds: [f32; 4],
    /// Interface image ordinals, not process-image handles.
    pub images: Option<[u32; 2]>,
    pub peers: [Option<WidgetId>; 2],
    pub latch: u8,
    pub input_blocked: u8,
    pub changed: u8,
    pub previous_changed: u8,
    pub armed: u8,
    pub active: u8,
    ready: bool,
    failed: bool,
}
impl Toggle {
    pub fn new(id: WidgetId, key: u32) -> Self {
        Self {
            id,
            source_key: key,
            bounds: [0.; 4],
            images: None,
            peers: [None; 2],
            latch: 0,
            input_blocked: 0,
            changed: 0,
            previous_changed: 0,
            armed: 0,
            active: 0,
            ready: false,
            failed: false,
        }
    }
    pub fn initialize(&mut self, bounds: [f32; 4]) -> Result<(), String> {
        if self.ready || self.failed {
            return Err("Image trigger initialization cannot replay".into());
        }
        self.bounds = bounds;
        self.latch = 0;
        self.input_blocked = 0;
        self.changed = 0;
        self.previous_changed = 0;
        self.armed = 0;
        self.active = 0;
        self.peers = [None; 2];
        self.ready = true;
        Ok(())
    }
    pub fn set_images(&mut self, images: [u32; 2]) -> Result<(), String> {
        self.require_ready()?;
        self.images = Some(images);
        Ok(())
    }
    pub fn image(&self) -> Result<u32, String> {
        self.require_ready()?;
        Ok(self.images.ok_or("Image trigger resources absent")?[usize::from(self.active != 0)])
    }
    fn require_ready(&self) -> Result<(), String> {
        if self.ready && !self.failed {
            Ok(())
        } else {
            Err("Image trigger is incomplete or failed".into())
        }
    }
    pub fn event(&mut self, host: &mut impl Events, phase: u32, detail: u32) -> Result<(), String> {
        self.require_ready()?;
        let result = self.event_inner(host, phase, detail);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    fn event_inner(
        &mut self,
        host: &mut impl Events,
        phase: u32,
        detail: u32,
    ) -> Result<(), String> {
        self.previous_changed = self.changed;
        self.changed = 0;
        if self.input_blocked != 0 || phase == values::FRONTEND_TRIGGER_IDLE {
            return Ok(());
        }
        match phase {
            4 | 5 => {
                if self.armed == 1 && self.latch == 0 {
                    host.click_sound()?;
                    self.active = 1;
                    for peer in self.peers.into_iter().flatten() {
                        host.clear_peer(peer)?;
                    }
                    self.changed = 1;
                    self.latch = 1;
                }
            }
            6 => {
                self.changed = 0;
                self.latch = 0;
                self.armed = 0;
            }
            _ => self.latch = 0,
        }
        if phase == 3 {
            self.armed = 0;
            host.message(values::FRONTEND_TRIGGER_LEAVE, self.source_key, 0)?;
            return Ok(());
        }
        if phase == 2 {
            self.armed = 1;
            host.message(values::FRONTEND_TRIGGER_ENTER, self.source_key, 0)?;
            return Ok(());
        }
        if self.changed != 0 {
            host.message(values::FRONTEND_TRIGGER_CHANGED, self.source_key, detail)?;
        }
        Ok(())
    }
}
