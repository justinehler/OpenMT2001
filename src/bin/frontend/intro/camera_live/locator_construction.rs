//! Retained H business-locator constructor, beginning at 40b760.
//! This owner is distinct from C's city/locator pages and the visible renderer.
use super::{
    clock_construction::{Input, assign_images},
    typed_panel::*,
    *,
};
use crate::intro::camera_live::visual_construction::Visual;

/// Source region slots retain the two unwritten holes as None. Names identify
/// resources in the caller's model; they are never captions or language text.
fn regions(
    mut resolve: impl FnMut(&str) -> Result<[f32; 4], String>,
) -> Result<[Option<[f32; 4]>; values::LOCATOR_REGIONS], String> {
    let names = [
        Some("BAP_COM_TOP_TITLE_AREA"),
        Some("BAP_COM_BACKING"),
        Some("BAP_COM_TOPBLUE_BACKING"),
        Some("BAP_COM_PREV"),
        Some("BAP_COM_NEXT"),
        Some("BAP_COM_BUSINESS_DROP_LABEL"),
        Some("BAP_COM_DROP_DOWN_BUTTON"),
        Some("BAP_COM_HOURS_LABEL"),
        Some("BAP_COM_COMMODIDTY_TITLE"),
        None,
        Some("BAP_COM_RENT_TITLE"),
        Some("BAP_COM_CURRENT_TITLE"),
        Some("BAP_COM_TOTALRENT_TITLE"),
        Some("BAP_COM_POTENTIALRENT_TITLE"),
        Some("BAP_COM_COMMODITY_LIST"),
        None,
        Some("BAP_COM_RENT_LIST"),
        Some("BAP_COM_TENNANTS_LIST"),
        Some("BAP_COM_TOTALRENT_LIST"),
        Some("BAP_COM_POTENTIALRENT_LIST"),
        Some("BAP_COM_BOTTOM_AREA"),
        Some("BAP_COM_OK_BUTTON"),
        Some("BAP_COM_APPLY_BUTTON"),
        Some("BAP_COM_TENNANTS_TYPE_LEFT"),
        Some("BAP_COM_TENNANTS_TYPE_AREA"),
        Some("BAP_COM_TENNANTS_TYPE_RIGHT"),
        Some("BAP_COM_TOTALRENT_TYPE_LEFT"),
        Some("BAP_COM_TOTALRENT_TYPE_AREA"),
        Some("BAP_COM_TOTALRENT_TYPE_RIGHT"),
        Some("BAP_COM_COMM_ICON_ROW1"),
        Some("BAP_COM_RENT_ROW1_LEFT"),
        Some("BAP_COM_RENT_ROW1_RIGHT"),
    ];
    let mut out = [None; values::LOCATOR_REGIONS];
    for (slot, name) in names.into_iter().enumerate() {
        if let Some(name) = name {
            out[slot] = Some(resolve(name)?);
        }
    }
    Ok(out)
}

pub struct Control {
    pub key: u32,
    pub visual: Visual,
    pub visible: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Born,
    Labels,
    Controls,
    Failed,
}
pub struct Locator {
    pub owner: PanelOwner,
    pub regions: [Option<[f32; 4]>; values::LOCATOR_REGIONS],
    pub labels: [RetainedText; values::LOCATOR_TEXTS],
    pub controls: Vec<Box<Control>>,
    pub stage: Stage,
}
impl Locator {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(builder, PanelId::H, 0x237c, None)?,
            regions: [None; values::LOCATOR_REGIONS],
            labels: std::array::from_fn(|_| RetainedText::new([0.; 4])),
            controls: Vec::new(),
            stage: Stage::Born,
        })
    }
    fn bounds(&self, slot: usize) -> Result<[f32; 4], String> {
        self.regions
            .get(slot)
            .copied()
            .flatten()
            .ok_or("Locator region has no reached writer".into())
    }
    /// A separately verifiable constructor prefix. It cannot register or show
    /// until the specialized composite and final toggle writes are installed.
    pub fn layout_prefix(
        &mut self,
        builder: &mut Builder,
        input: &Input,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.stage != Stage::Born {
            return Err("Locator prefix cannot replay".into());
        }
        let result = self.prefix_inner(builder, input, fonts);
        if result.is_err() {
            self.stage = Stage::Failed;
        }
        result
    }
    fn prefix_inner(
        &mut self,
        builder: &mut Builder,
        input: &Input,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        self.regions = regions(|name| named(builder, self.owner.id, name))?;
        for (index, region, style, x, y, identifier) in values::LOCATOR_LABEL_LAYOUT {
            let bounds = self.bounds(region)?;
            let label = &mut self.labels[index];
            label.text.style440650(style, x, y);
            label.text.extent440900(bounds)?;
            label.text.set_font(fonts, values::LOCATOR_FONT)?;
            label.clear()?;
            label.text.visible = 1;
            if let Some(id) = identifier {
                label.identifier(fonts, id)?;
            } else {
                label
                    .text
                    .literal441770_unaligned(fonts, &input.empty, &mut label.x)?;
            }
        }
        self.stage = Stage::Labels;
        for (key, region) in values::LOCATOR_CONTROL_REGIONS.into_iter().enumerate() {
            let bounds = self.bounds(region)?;
            self.owner.child(key as u32);
            self.controls.push(Box::new(Control {
                key: key as u32,
                visual: Visual::normal_fields(),
                visible: false,
            }));
            let row = self.controls.last_mut().unwrap();
            row.visual.initialize442600(bounds)?;
            assign_images(
                &mut row.visual,
                &input.images,
                values::LOCATOR_CONTROL_IMAGES[key],
            )?;
            row.visual
                .scalars
                .insert(0x13c, values::LOCATOR_CONTROL_MODE);
            if let Some(id) = values::LOCATOR_CONTROL_TEXT[key] {
                row.visual.caption_identifier442960(fonts, id)?;
            } else {
                row.visual.caption_literal442a20(fonts, &input.empty)?;
            }
            row.visual.caption.extent440900(bounds)?;
            row.visual.caption.set_font(fonts, values::LOCATOR_FONT)?;
            row.visual.caption.style440650(
                values::PANEL_CENTER_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            row.visible = true;
        }
        for row in &mut self.controls[8..] {
            row.visual.scalars.insert(0x13c, values::LOCATOR_RENT_MODE);
        }
        self.stage = Stage::Controls;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intro::camera_live::primitive_factory::tests as primitive;
    use crate::ui_text::case_zero_text::fixtures;
    fn primary() -> Primary {
        let mut data = (*primitive::data()).clone();
        let mut models = Vec::new();
        for entry in registration::PRIMARY {
            if let registration::Descriptor::Model(i) = entry.descriptor {
                let path = format!("invented/harbor-{i}.tm");
                data.models.primary[i as usize] = path.as_bytes().to_vec();
                let mut model = primitive::model(2);
                model.source.panel = entry.id;
                model.source.path = path;
                if entry.id == PanelId::H {
                    regions(|name| {
                        let mut record = [0; 35];
                        record[..name.len()].copy_from_slice(name.as_bytes());
                        record[33] = 1;
                        model.records35.push(record);
                        Ok([2., 4., 120., 42.])
                    })
                    .unwrap();
                }
                models.push(model);
            }
        }
        Primary::new(Arc::new(data), models).unwrap()
    }
    fn fonts() -> Fonts {
        let mut f = fixtures::fonts();
        let base = f.fonts[&0].clone();
        f.fonts.insert(values::LOCATOR_FONT, base);
        f
    }
    fn input() -> Input {
        Input {
            images: (0..400)
                .map(|i| {
                    (
                        i,
                        super::super::super::super::visual_construction::ImageRef::Invalid,
                    )
                })
                .collect(),
            initial_text: b"quartz".to_vec(),
            empty: Vec::new(),
        }
    }
    #[test]
    fn prefix_retains_embedded_texts_and_allocated_order_without_registering() {
        let mut p = primary();
        let mut l = Locator::begin(&mut p.builder).unwrap();
        let mut f = fonts();
        l.layout_prefix(&mut p.builder, &input(), &mut f).unwrap();
        assert_eq!(l.owner.descriptor, DescriptorIdentity::Archive(PanelId::H));
        assert_eq!(registration::PRIMARY[5].id, l.owner.id);
        assert_eq!(l.labels.len(), 17);
        assert_eq!(l.controls.len(), 10);
        assert_eq!(
            l.owner
                .panel
                .children
                .iter()
                .map(|id| id.kind)
                .collect::<Vec<_>>(),
            (0..10).map(WidgetKind::PrimaryChild).collect::<Vec<_>>()
        );
        assert_eq!(l.stage, Stage::Controls);
        assert!(!l.owner.layout_complete());
        assert!(l.owner.show().is_err());
        assert!(p.register_panel(&mut l.owner).is_err());
        for (index, _, _, _, _, id) in values::LOCATOR_LABEL_LAYOUT {
            if id.is_some() {
                assert!(l.labels[index].text.group.count > 0);
            }
        }
        assert_eq!(l.regions[9], None);
        assert_eq!(l.regions[15], None);
        assert!(l.layout_prefix(&mut p.builder, &input(), &mut f).is_err());
    }
    #[test]
    fn failed_prefix_keeps_reached_children_and_disallows_replay() {
        let mut p = primary();
        let mut l = Locator::begin(&mut p.builder).unwrap();
        let mut resources = input();
        resources.images.clear();
        assert!(
            l.layout_prefix(&mut p.builder, &resources, &mut fonts())
                .is_err()
        );
        assert_eq!(l.controls.len(), 1);
        assert_eq!(l.owner.panel.children.len(), 1);
        assert_eq!(l.stage, Stage::Failed);
        assert!(!l.owner.layout_complete());
        assert!(l.labels[3].text.group.count > 0);
        assert!(
            l.layout_prefix(&mut p.builder, &input(), &mut fonts())
                .is_err()
        );
    }
}
