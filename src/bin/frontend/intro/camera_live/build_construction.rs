//! Incremental source-owned Build manager (439be0/420f20). The retained
//! catalog supplies geometry; executable descriptions and images are borrowed
//! from their real resource owner. No complete process graph is activated here.
use super::{typed_panel::*, *};
use crate::intro::camera_live::visual_construction::{ImageRef, Visual};

pub struct RegionDescription {
    pub name: String,
    pub colors: [u32; 4],
}
pub struct StageDescription {
    pub name: String,
    pub image: usize,
}
/// Descriptions are executable resource data, never localized text embedded in
/// this constructor. Images are the already registered process image owners.
pub struct Resources {
    pub regions: [RegionDescription; 6],
    pub stages: [StageDescription; 4],
    pub images: BTreeMap<usize, ImageRef>,
    pub stage_images: [usize; 5],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstructionPhase {
    Bound,
    Stages,
    Failed,
}
pub struct Region {
    pub bounds: [f32; 4],
    pub colors: [u32; 4],
}
pub struct Stage {
    pub id: WidgetId,
    pub bounds: [f32; 4],
    pub visual: Visual,
    pub disabled: u8,
}
pub struct BuildManager {
    pub owner: PanelOwner,
    pub regions: Vec<Region>,
    pub stages: Vec<Box<Stage>>,
    pub phase: ConstructionPhase,
    pub category: Option<u32>,
    pub picked: Option<u32>,
}
impl BuildManager {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(builder, PanelId::G, values::BUILD_OWNER_SPAN, None)?,
            regions: Vec::new(),
            stages: Vec::new(),
            phase: ConstructionPhase::Bound,
            category: None,
            picked: None,
        })
    }
    /// First 420f20 allocation prefix. Retain each child before any initializer
    /// can fail. Later labels/lists/sliders must return before finish_layout.
    pub fn construct_stages(
        &mut self,
        builder: &mut Builder,
        resources: &Resources,
    ) -> Result<(), String> {
        if self.phase != ConstructionPhase::Bound {
            return Err("Build manager stage construction cannot replay".into());
        }
        self.phase = ConstructionPhase::Failed;
        for description in &resources.regions {
            self.regions.push(Region {
                bounds: named(builder, PanelId::G, &description.name)?,
                colors: description.colors,
            });
        }
        for (index, description) in resources.stages.iter().enumerate() {
            let mut bounds = named(builder, PanelId::G, &description.name)?;
            bounds[1] -= values::BUILD_STAGE_OFFSETS[index];
            bounds[3] -= values::BUILD_STAGE_OFFSETS[index];
            let id = self.owner.child(index as u32);
            self.stages.push(Box::new(Stage {
                id,
                bounds,
                visual: Visual::normal_fields(),
                disabled: 0,
            }));
            let stage = self.stages.last_mut().unwrap();
            stage.visual.initialize442600(bounds)?;
            //442760 images retain the supplied normal/down/disabled/hover/extra
            //identities; 442780 then installs the separate icon rectangle/image.
            for (offset, slot) in [0x300, 0x304, 0x308, 0x30c, 0x310]
                .into_iter()
                .zip(resources.stage_images)
            {
                stage.visual.images.insert(
                    offset,
                    *resources
                        .images
                        .get(&slot)
                        .ok_or("Build stage style image absent")?,
                );
            }
            stage
                .visual
                .images
                .insert(0x348, stage.visual.images[&0x300]);
            stage.visual.images.insert(
                0x32c,
                *resources
                    .images
                    .get(&description.image)
                    .ok_or("Build stage icon absent")?,
            );
            stage.visual.icon_bounds = [bounds[0], bounds[1], bounds[2], bounds[3], 0.5];
            stage
                .visual
                .scalars
                .insert(0x13c, values::BUILD_CONTROL_MODE);
        }
        self.stages.last_mut().unwrap().disabled = 1;
        self.phase = ConstructionPhase::Stages;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intro::camera_live::primitive_factory::tests as primitive;
    pub(super) fn primary() -> Primary {
        let mut data = (*primitive::data()).clone();
        let models = registration::PRIMARY
            .iter()
            .filter_map(|entry| {
                let registration::Descriptor::Model(i) = entry.descriptor else {
                    return None;
                };
                let path = format!("authored/panel_{i}.tm");
                data.models.primary[i as usize] = path.as_bytes().to_vec();
                let mut model = primitive::model(5);
                model.source.panel = entry.id;
                model.source.path = path;
                Some(model)
            })
            .collect();
        Primary::new(Arc::new(data), models).unwrap()
    }
    fn resources() -> Resources {
        Resources {
            regions: std::array::from_fn(|i| RegionDescription {
                name: format!("zone{i}"),
                colors: [i as u32; 4],
            }),
            stages: std::array::from_fn(|i| StageDescription {
                name: format!("button{i}"),
                image: i,
            }),
            images: (0..8).map(|i| (i, ImageRef::Invalid)).collect(),
            stage_images: [0, 1, 2, 3, 4],
        }
    }
    #[test]
    fn bound_descriptor_and_ordered_stage_prefix_remain_incomplete() {
        let mut p = primary();
        let mut g = BuildManager::begin(&mut p.builder).unwrap();
        assert_eq!(g.owner.descriptor, DescriptorIdentity::Archive(PanelId::G));
        g.construct_stages(&mut p.builder, &resources()).unwrap();
        assert_eq!(g.phase, ConstructionPhase::Stages);
        assert_eq!(g.regions.len(), 6);
        assert_eq!(
            g.stages.iter().map(|s| s.id.kind).collect::<Vec<_>>(),
            (0..4).map(WidgetKind::PrimaryChild).collect::<Vec<_>>()
        );
        assert_eq!(g.owner.panel.children.len(), 4);
        assert_eq!(
            g.stages.iter().map(|s| s.disabled).collect::<Vec<_>>(),
            [0, 0, 0, 1]
        );
        assert!(!g.owner.layout_complete());
        assert!(g.owner.mark_registered().is_err());
        assert!(p.register_panel(&mut g.owner).is_err());
        assert!(p.require_complete().is_err());
        assert!(g.construct_stages(&mut p.builder, &resources()).is_err());
    }
    #[test]
    fn stage_failure_retains_first_allocated_visual_and_forbids_retry() {
        let mut p = primary();
        let mut g = BuildManager::begin(&mut p.builder).unwrap();
        let mut input = resources();
        input.images.remove(&2);
        assert!(g.construct_stages(&mut p.builder, &input).is_err());
        assert_eq!(g.phase, ConstructionPhase::Failed);
        assert_eq!(g.stages.len(), 1);
        assert_eq!(g.owner.panel.children.len(), 1);
        assert!(g.stages[0].visual.images.contains_key(&0x304));
        assert!(g.construct_stages(&mut p.builder, &resources()).is_err());
        assert!(!g.owner.layout_complete());
    }
}
