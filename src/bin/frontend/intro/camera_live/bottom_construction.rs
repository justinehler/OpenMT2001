//! E's retained three-control graph and 425120/4253a0/425490 consumers.
use super::{
    clock_construction::{Input, assign_images},
    typed_panel::PanelOwner,
    *,
};
use crate::intro::camera_live::visual_construction::{ImageRef, Visual};
use openmt2001::gameplay_values::panels as values;

pub struct Control {
    pub slot: u32,
    pub visual: Visual,
    pub tooltip: Option<u32>,
    pub literal: bool,
    pub shown: bool,
}
pub struct Bottom {
    pub owner: PanelOwner,
    pub backing: [f32; 4],
    pub compass_bounds: [f32; 4],
    pub controls: Vec<Box<Control>>,
    pub active_compass: Option<WidgetId>,
    pub failed: bool,
    images: BTreeMap<usize, ImageRef>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    ToggleStrategic,
    ToggleSpeed,
    OpenManager,
}
impl Bottom {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        let owner = PanelOwner::bind(builder, PanelId::E, 0x3a8, None)?;
        let model = builder.resources.model(PanelId::E)?;
        let last = model
            .frame_count()
            .checked_sub(1)
            .ok_or("Bottom model has no frames")? as usize;
        let [backing, compass_bounds] = crate::navigation::retained_regions(|part| {
            model
                .region(part, last)?
                .ok_or("Bottom model layout region absent".into())
        })?;
        Ok(Self {
            owner,
            backing,
            compass_bounds,
            controls: Vec::new(),
            active_compass: None,
            failed: false,
            images: BTreeMap::new(),
        })
    }
    pub fn layout(&mut self, builder: &mut Builder, input: &Input) -> Result<(), String> {
        if self.failed || !self.controls.is_empty() {
            return Err("Bottom layout cannot replay".into());
        }
        let result = self.layout_inner(builder, input);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    fn layout_inner(&mut self, builder: &mut Builder, input: &Input) -> Result<(), String> {
        self.images = input.images.clone();
        let [mut left, top, mut right, bottom] = self.compass_bounds;
        for (slot, shift) in values::BOTTOM_CONTROL_SHIFTS.into_iter().enumerate() {
            left += shift;
            right += shift;
            let bounds = [left, top, right, bottom];
            self.controls.push(Box::new(Control {
                slot: slot as u32,
                visual: Visual::normal_fields(),
                tooltip: None,
                literal: false,
                shown: true,
            }));
            self.owner.child(slot as u32);
            let control = self.controls.last_mut().unwrap();
            control.visual.initialize442600(bounds)?;
            control
                .visual
                .scalars
                .insert(0x13c, values::BOTTOM_CONTROL_MODE);
            assign_images(
                &mut control.visual,
                &self.images,
                values::BOTTOM_CONTROL_IMAGES[slot].map(|i| (i != usize::MAX).then_some(i)),
            )?;
            if let Some(index) = values::BOTTOM_OVERLAYS[slot] {
                control.visual.icon_bounds = [bounds[0], bounds[1], bounds[2], bounds[3], 0.5];
                control.visual.images.insert(
                    0x32c,
                    *self
                        .images
                        .get(&index)
                        .ok_or("Bottom overlay image missing")?,
                );
            }
            if slot == 1 {
                control.visual.images.insert(
                    0x310,
                    *self
                        .images
                        .get(&values::BOTTOM_SPEED_ALTERNATE_IMAGES[0])
                        .ok_or("Bottom alternate image missing")?,
                );
            }
        }
        self.controls[2].tooltip = Some(values::BOTTOM_MANAGER_CAPTION);
        self.active_compass = self.owner.panel.children.first().copied();
        self.owner.panel.requested = 1;
        self.owner.finish_layout(builder)
    }
    fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Bottom failed lifecycle cannot replay".into());
        }
        self.owner.require_registered()
    }
    ///425400 changes the generic node caption, never its embedded Text.
    pub fn mode_caption(&mut self, mode: u32) -> Result<(), String> {
        self.ready()?;
        self.controls[0].literal = false;
        self.controls[0].tooltip =
            Some(values::BOTTOM_MODE_CAPTIONS[usize::from(mode == values::BOTTOM_STRATEGIC_MODE)]);
        Ok(())
    }
    pub fn reset(&mut self, network: bool, mode: u32) -> Result<(), String> {
        self.ready()?;
        self.controls[1]
            .visual
            .scalars
            .insert(0x333, u32::from(network));
        if network {
            self.controls[1].visual.scalars.insert(0x335, 0);
        }
        self.mode_caption(mode)?;
        self.owner
            .events
            .push(typed_panel::ConstructionEvent::Reset);
        Ok(())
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
    pub fn set_speed(&mut self, fast: bool) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            let indices = if fast {
                values::BOTTOM_FAST_IMAGES
            } else {
                values::BOTTOM_CONTROL_IMAGES[1]
            };
            assign_images(
                &mut self.controls[1].visual,
                &self.images,
                indices.map(Some),
            )?;
            let index = values::BOTTOM_SPEED_ALTERNATE_IMAGES[usize::from(fast)];
            self.controls[1].visual.images.insert(
                0x310,
                *self
                    .images
                    .get(&index)
                    .ok_or("Bottom speed alternate missing")?,
            );
            self.controls[1].literal = false;
            self.controls[1].tooltip = Some(values::BOTTOM_SPEED_CAPTIONS[usize::from(fast)]);
            Ok(())
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    /// Commands are dispatched synchronously by the containing camera/speed/manager owner.
    pub fn event(&self, code: u32, slot: u32) -> Result<Option<Action>, String> {
        self.ready()?;
        Ok(if code == 12 {
            match slot {
                0 => Some(Action::ToggleStrategic),
                1 => Some(Action::ToggleSpeed),
                2 => Some(Action::OpenManager),
                _ => None,
            }
        } else {
            None
        })
    }
}
impl Primary {
    pub fn construct_bottom(&mut self, input: &Input) -> Result<(), String> {
        if self.bottom.is_some() || self.phase == Phase::Failed {
            return Err("Bottom construction cannot replay".into());
        }
        let next = self
            .group
            .as_ref()
            .map(|g| g.links.len())
            .ok_or("D must register first")?;
        if registration::PRIMARY.get(next).map(|e| e.id) != Some(PanelId::E) {
            return Err("Bottom construction requires Primary registration slot 10".into());
        }
        let result = (|| {
            self.bottom = Some(Bottom::begin(&mut self.builder)?);
            self.bottom
                .as_mut()
                .unwrap()
                .layout(&mut self.builder, input)?;
            let mut bottom = self.bottom.take().unwrap();
            let result = self.register_panel(&mut bottom.owner);
            self.bottom = Some(bottom);
            result
        })();
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn bottom(&self) -> Option<&Bottom> {
        self.bottom.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intro::camera_live::{
        group_dispatch::Links, panel_models::CpuPart, primitive_factory::tests as primitive,
    };
    fn input() -> Input {
        Input {
            images: (0..400).map(|i| (i, ImageRef::Invalid)).collect(),
            initial_text: Vec::new(),
            empty: Vec::new(),
        }
    }
    fn primary() -> Primary {
        let mut data = (*primitive::data()).clone();
        let mut models = Vec::new();
        for entry in registration::PRIMARY {
            if let registration::Descriptor::Model(i) = entry.descriptor {
                let path = format!("invented/source-{i}.tm");
                data.models.primary[i as usize] = path.as_bytes().to_vec();
                let mut model = primitive::model(2);
                model.source.panel = entry.id;
                model.source.path = path;
                if entry.id == PanelId::E {
                    for _ in 0..2 {
                        model.parts.push(CpuPart {
                            header: model.parts[0].header,
                            indices: model.parts[0].indices.clone(),
                        });
                    }
                }
                models.push(model);
            }
        }
        Primary::new(Arc::new(data), models).unwrap()
    }
    fn frontier(p: &mut Primary, count: usize) {
        let ids = registration::PRIMARY[..count]
            .iter()
            .map(|e| e.id)
            .collect::<Vec<_>>();
        p.group = Some(PointerGroup {
            enabled: 0,
            blocks_input: 0,
            links: Links::synthetic_draw_order(&ids),
            dwell: None,
            selected: None,
            hovered: None,
            key_target: None,
        });
    }
    fn bottom() -> (Primary, Bottom) {
        let mut p = primary();
        let mut b = Bottom::begin(&mut p.builder).unwrap();
        b.layout(&mut p.builder, &input()).unwrap();
        (p, b)
    }
    #[test]
    fn constructor_registers_three_retained_controls_at_slot_ten() {
        let (mut p, mut b) = bottom();
        assert_eq!(b.owner.id, PanelId::E);
        assert_eq!(b.owner.descriptor, DescriptorIdentity::Archive(PanelId::E));
        assert!(matches!(
            registration::PRIMARY[10].descriptor,
            registration::Descriptor::Model(6)
        ));
        assert_eq!(
            b.controls.iter().map(|c| c.slot).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        assert_eq!(
            b.owner.events,
            [
                typed_panel::ConstructionEvent::Bound,
                typed_panel::ConstructionEvent::Child(0),
                typed_panel::ConstructionEvent::Child(1),
                typed_panel::ConstructionEvent::Child(2),
                typed_panel::ConstructionEvent::LayoutReturned
            ]
        );
        assert_eq!(b.active_compass, Some(b.owner.panel.children[0]));
        assert_eq!(b.owner.panel.requested, 1);
        assert_eq!(
            b.controls[1].visual.icon_bounds[..4],
            b.controls[1].visual.caption.bounds
        );
        assert_eq!(b.controls[2].tooltip, Some(values::BOTTOM_MANAGER_CAPTION));
        frontier(&mut p, 9);
        assert!(p.register_panel(&mut b.owner).is_err());
        frontier(&mut p, 10);
        p.register_panel(&mut b.owner).unwrap();
        assert_eq!(p.group().unwrap().links.head, Some(PanelId::E));
        assert_eq!(p.group().unwrap().links.len(), 11);
        assert!(p.require_complete().is_err());
    }
    #[test]
    fn visibility_network_and_caption_resets_keep_owners_and_texts() {
        let (mut p, mut b) = bottom();
        frontier(&mut p, 10);
        p.register_panel(&mut b.owner).unwrap();
        let owners = b
            .controls
            .iter()
            .map(|c| &**c as *const Control)
            .collect::<Vec<_>>();
        b.controls[1].visual.scalars.insert(0x335, 1);
        b.reset(false, 0).unwrap();
        assert_eq!(b.controls[1].visual.scalars[&0x335], 1);
        assert_eq!(b.controls[0].tooltip, Some(values::BOTTOM_MODE_CAPTIONS[0]));
        b.reset(true, values::BOTTOM_STRATEGIC_MODE).unwrap();
        assert_eq!(b.controls[1].visual.scalars[&0x333], 1);
        assert_eq!(b.controls[1].visual.scalars[&0x335], 0);
        assert_eq!(b.controls[0].tooltip, Some(values::BOTTOM_MODE_CAPTIONS[1]));
        assert_eq!(b.controls[0].visual.caption.group.count, 0);
        p.group.as_mut().unwrap().selected = b.active_compass;
        b.hide(p.group.as_mut().unwrap()).unwrap();
        assert_eq!(p.group().unwrap().selected, None);
        b.show().unwrap();
        assert_eq!(b.owner.panel.requested, 1);
        assert_eq!(
            owners,
            b.controls
                .iter()
                .map(|c| &**c as *const Control)
                .collect::<Vec<_>>()
        );
        b.set_speed(true).unwrap();
        assert_eq!(
            b.controls[1].tooltip,
            Some(values::BOTTOM_SPEED_CAPTIONS[1])
        );
        assert_eq!(b.event(12, 0).unwrap(), Some(Action::ToggleStrategic));
        assert_eq!(b.event(12, 1).unwrap(), Some(Action::ToggleSpeed));
        assert_eq!(b.event(12, 2).unwrap(), Some(Action::OpenManager));
        assert_eq!(b.event(1, 0).unwrap(), None);
    }
    #[test]
    fn failure_retains_first_child_and_never_registers_or_replays() {
        let mut p = primary();
        let mut b = Bottom::begin(&mut p.builder).unwrap();
        let mut bad = input();
        bad.images.clear();
        assert!(b.layout(&mut p.builder, &bad).is_err());
        assert_eq!(b.controls.len(), 1);
        assert_eq!(b.owner.panel.children.len(), 1);
        assert!(b.layout(&mut p.builder, &input()).is_err());
        frontier(&mut p, 10);
        assert!(p.register_panel(&mut b.owner).is_err());
        assert!(b.reset(false, 0).is_err());
    }
    #[test]
    fn containing_constructor_obeys_order_and_does_not_replay() {
        let mut p = primary();
        assert!(p.construct_bottom(&input()).is_err());
        assert!(p.bottom().is_none());
        frontier(&mut p, 10);
        p.construct_bottom(&input()).unwrap();
        assert!(p.bottom().unwrap().owner.require_registered().is_ok());
        assert!(p.construct_bottom(&input()).is_err());
    }
}
