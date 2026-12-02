//! Secondary confirmation shell (4910b0). All specialized slots are RET.
//! An empty specialized child list is source behavior, not a missing layout.

use super::*;
use openmt2001::gameplay_values::panels as values;

pub struct Confirmation {
    pub owner: PanelOwner,
}
impl Confirmation {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(
                builder,
                PanelId::Frontend(13),
                values::FRONTEND_CONFIRMATION_SPAN,
                None,
            )?,
        })
    }
    pub fn layout(&mut self, builder: &mut Builder) -> Result<(), String> {
        self.owner.finish_layout(builder)
    }
    pub fn register(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        self.owner.register_in_group(group)
    }
    pub fn show(&mut self) -> Result<(), String> {
        self.owner.show().map(|_| ())
    }
    pub fn hide(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        self.owner.hide(group).map(|_| ())
    }
    pub fn reset(&mut self) -> Result<(), String> {
        self.owner.require_registered()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    pub fn event(&self, _code: u32, _action: u32) -> Result<(), String> {
        self.owner.require_registered()
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::frontend_test_support as fixture;
    use super::*;
    use crate::intro::camera_live::ui_graph::{WidgetId, WidgetKind};
    #[test]
    fn confirmation_binds_once_registers_exact_slot_and_retains_caption() {
        let mut builder = fixture::builder(13, &[]);
        let mut panel = Confirmation::begin(&mut builder).unwrap();
        assert!(panel.reset().is_err());
        assert!(panel.show().is_err());
        panel.layout(&mut builder).unwrap();
        assert_eq!(
            panel.owner.events,
            [ConstructionEvent::Bound, ConstructionEvent::LayoutReturned]
        );
        assert!(panel.owner.panel.children.is_empty());
        assert_eq!(
            panel.owner.descriptor,
            DescriptorIdentity::Archive(PanelId::Frontend(13))
        );
        assert_eq!(panel.owner.panel.group, Group::Secondary);
        assert_eq!(
            builder
                .resources
                .descriptor(panel.owner.id)
                .unwrap()
                .definition,
            builder.resources.model(panel.owner.id).unwrap().definition
        );
        assert!(panel.register(&mut fixture::group(12)).is_err());
        let mut group = fixture::group(13);
        panel.register(&mut group).unwrap();
        assert_eq!(group.links.head, Some(panel.owner.id));
        assert_eq!(group.links.len(), 14);
        let caption = &panel.owner.caption as *const Text;
        panel.show().unwrap();
        panel.show().unwrap();
        group.selected = Some(WidgetId {
            panel: panel.owner.id,
            kind: WidgetKind::Panel,
        });
        panel.hide(&mut group).unwrap();
        panel.reset().unwrap();
        panel.event(73, 46).unwrap();
        assert_eq!(panel.owner.panel.requested, 0);
        assert_eq!(group.selected, None);
        assert_eq!(caption, &panel.owner.caption as *const Text);
        assert!(panel.layout(&mut builder).is_err());
        assert!(Confirmation::begin(&mut builder).is_err());
        assert!(panel.register(&mut group).is_err());
        assert_eq!(
            panel
                .owner
                .events
                .iter()
                .filter(|e| **e == ConstructionEvent::Show)
                .count(),
            1
        );
    }
    #[test]
    fn same_count_with_wrong_predecessor_identity_is_rejected() {
        let mut builder = fixture::builder(13, &[]);
        let mut panel = Confirmation::begin(&mut builder).unwrap();
        panel.layout(&mut builder).unwrap();
        let mut group = fixture::group(12);
        group.links.register(PanelId::D).unwrap();
        assert!(panel.register(&mut group).is_err());
        assert!(panel.event(9, 4).is_err());
    }
}

impl Secondary {
    pub fn confirmation(&self) -> Option<&frontend_confirmation_construction::Confirmation> {
        self.confirmation.as_ref()
    }
    pub fn construct_confirmation(&mut self) -> Result<(), String> {
        self.admit(13)?;
        let result = (|| {
            self.confirmation = Some(frontend_confirmation_construction::Confirmation::begin(
                &mut self.builder,
            )?);
            let panel = self.confirmation.as_mut().unwrap();
            panel.layout(&mut self.builder)?;
            Self::register(&mut self.group, &mut panel.owner)
        })();
        self.failed = result.is_err();
        result
    }
}

impl Secondary {
    pub fn show_confirmation(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.confirmation
            .as_mut()
            .ok_or("Confirmation absent")?
            .show()
    }
    pub fn hide_confirmation(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.confirmation
            .as_mut()
            .ok_or("Confirmation absent")?
            .hide(&mut self.group)
    }
    pub fn reset_confirmation(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.confirmation
            .as_mut()
            .ok_or("Confirmation absent")?
            .reset()
    }
}
#[cfg(test)]
mod containing_tests {
    use super::*;
    #[test]
    fn containing_confirmation_requires_actual_frontier_and_retains_owner() {
        let mut secondary = super::super::tests::secondary();
        assert!(secondary.construct_confirmation().is_err());
        assert!(secondary.confirmation().is_none());
        // Authored topology only; this does not supply preceding real layouts.
        secondary.group = super::super::super::frontend_test_support::group(13);
        secondary.construct_confirmation().unwrap();
        secondary.show_confirmation().unwrap();
        secondary.hide_confirmation().unwrap();
        secondary.reset_confirmation().unwrap();
        assert!(secondary.construct_confirmation().is_err());
        assert!(secondary.require_complete().is_err());
    }
}
