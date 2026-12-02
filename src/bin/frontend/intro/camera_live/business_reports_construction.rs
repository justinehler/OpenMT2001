//! Typed BAP Reports panel, distinct from A's selected-business child.
//! Embedded Texts are retained independently of allocated Visual children.
use super::{typed_panel::*, *};

pub struct Resources {
    pub region_names: [String; 69],
    pub empty: Vec<u8>,
    pub hours: Vec<u8>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstructionPhase {
    Bound,
    Headers,
    Failed,
}
pub struct BusinessReports {
    pub owner: PanelOwner,
    pub regions: Vec<[f32; 4]>,
    pub cells: [RetainedText; 64],
    pub phase: ConstructionPhase,
    pub cleared: Vec<usize>,
}
impl BusinessReports {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(builder, PanelId::B, values::REPORT_OWNER_SPAN, None)?,
            regions: Vec::new(),
            cells: std::array::from_fn(|_| RetainedText::new([0.; 4])),
            phase: ConstructionPhase::Bound,
            cleared: Vec::new(),
        })
    }
    pub fn construct_headers(
        &mut self,
        builder: &mut Builder,
        r: &Resources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.phase != ConstructionPhase::Bound {
            return Err("Reports headers cannot replay".into());
        }
        self.phase = ConstructionPhase::Failed;
        for name in &r.region_names {
            self.regions.push(named(builder, PanelId::B, name)?);
        }
        for index in (0..self.cells.len()).rev() {
            self.cells[index].clear()?;
            self.cleared.push(index);
        }
        for [slot, region, style, inset, caption] in values::REPORT_HEADERS {
            let t = &mut self.cells[slot as usize];
            t.text.style440650(style, inset as i32, 0);
            t.text.extent440900(self.regions[region as usize])?;
            t.text.set_font(fonts, values::REPORT_TEXT_FONT)?;
            t.clear()?;
            t.text.line_mode = 1;
            match caption {
                0 => t.text.literal441770_unaligned(fonts, &r.empty, &mut t.x)?,
                1 => t.text.literal441770_unaligned(fonts, &r.hours, &mut t.x)?,
                id => t.identifier(fonts, id)?,
            }
        }
        self.phase = ConstructionPhase::Headers;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intro::camera_live::primitive_factory::tests as primitive;
    fn primary() -> Primary {
        let mut data = (*primitive::data()).clone();
        let mut models = Vec::new();
        for e in registration::PRIMARY {
            if let registration::Descriptor::Model(i) = e.descriptor {
                let path = format!("authored/report_{i}.tm");
                data.models.primary[i as usize] = path.as_bytes().to_vec();
                let mut m = primitive::model(4);
                if e.id == PanelId::B {
                    for frame in &mut m.frames {
                        for v in frame {
                            v[0] *= 20.;
                        }
                    }
                }
                m.source.panel = e.id;
                m.source.path = path;
                models.push(m);
            }
        }
        Primary::new(Arc::new(data), models).unwrap()
    }
    fn resources() -> Resources {
        Resources {
            region_names: std::array::from_fn(|_| "MAIN".into()),
            empty: Vec::new(),
            hours: b"47 beats".to_vec(),
        }
    }
    fn fonts() -> Fonts {
        let mut f = crate::ui_text::case_zero_text::fixtures::fonts();
        f.fonts
            .insert(values::REPORT_TEXT_FONT, f.fonts[&0].clone());
        f
    }
    #[test]
    fn descriptor_retains_sixty_four_embedded_texts_and_reverse_clear_order() {
        let mut p = primary();
        let mut b = BusinessReports::begin(&mut p.builder).unwrap();
        let before = b
            .cells
            .iter()
            .map(|t| t as *const RetainedText)
            .collect::<Vec<_>>();
        b.construct_headers(&mut p.builder, &resources(), &mut fonts())
            .unwrap();
        assert_eq!(b.owner.descriptor, DescriptorIdentity::Archive(PanelId::B));
        assert_eq!(b.regions.len(), 69);
        assert_eq!(b.cleared, (0..64).rev().collect::<Vec<_>>());
        assert!(b.owner.panel.children.is_empty());
        assert!(!b.owner.layout_complete());
        assert!(p.register_panel(&mut b.owner).is_err());
        assert!(p.require_complete().is_err());
        assert_eq!(
            before,
            b.cells
                .iter()
                .map(|t| t as *const RetainedText)
                .collect::<Vec<_>>()
        );
        assert!(b.cells[4].text.group.count > 0);
        assert_eq!(b.cells[4].text.font, values::REPORT_TEXT_FONT);
        assert!(
            b.construct_headers(&mut p.builder, &resources(), &mut fonts())
                .is_err()
        );
    }
    #[test]
    fn header_failure_retains_reached_embedded_writes_and_closes_replay() {
        let mut p = primary();
        let mut b = BusinessReports::begin(&mut p.builder).unwrap();
        let mut f = fonts();
        f.fonts.remove(&values::REPORT_TEXT_FONT);
        assert!(
            b.construct_headers(&mut p.builder, &resources(), &mut f)
                .is_err()
        );
        assert_eq!(b.phase, ConstructionPhase::Failed);
        assert_eq!(b.cleared.len(), 64);
        assert!(!b.owner.layout_complete());
        assert_eq!(b.cells[1].text.font, values::REPORT_TEXT_FONT);
        assert!(
            b.construct_headers(&mut p.builder, &resources(), &mut fonts())
                .is_err()
        );
    }
}
