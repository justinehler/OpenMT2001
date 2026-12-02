//! Move-only Secondary construction prefix. Archive copies precede binding;
//! each specialized layout returns before its exact registration boundary.
use super::super::visual_construction::Visual;
use super::super::{
    case_zero_text::Fonts,
    group_dispatch::Links,
    ui_graph::{PointerGroup, WidgetId},
};
use super::primary_construction::typed_panel::{self, ConstructionEvent, PanelOwner};
use super::*;
use openmt2001::gameplay_values::panels as values;

pub struct Secondary {
    builder: Builder,
    group: PointerGroup,
    failed: bool,
    resume: Option<resume_construction::Resume>,
    custom: Option<frontend_custom_construction::Custom>,
    tutorial: Option<frontend_tutorial_construction::Tutorial>,
    save_browser: Option<frontend_save_browser_construction::SaveBrowser>,
    board_selector: Option<frontend_board_construction::BoardSelector>,
    profiles: Option<frontend_profile_construction::Profiles>,
    frontend_prompt: Option<frontend_prompt_construction::Modal>,
    statistics: Option<frontend_stats_construction::Statistics>,
    mode_menu: Option<frontend_mode_construction::ModeMenu>,
    save_name: Option<frontend_save_name_construction::SaveName>,
    registration: Option<frontend_registration_construction::Registration>,
    confirmation: Option<frontend_confirmation_construction::Confirmation>,
    session_browser: Option<session_browser_construction::SessionBrowser>,
}
impl Secondary {
    pub fn new(
        data: Arc<ConstructionData>,
        models: Vec<CpuModel>,
        key_target: Option<WidgetId>,
    ) -> Result<Self, String> {
        let mut builder = Builder::new(Cells::interface_birth(), data);
        init::group43c570(
            &mut builder.cells,
            registration::group_address(Group::Secondary),
        )?;
        for model in models {
            builder.resources.insert_unbound_group_model(
                &builder.data.models,
                model,
                Group::Secondary,
            )?;
        }
        if builder.resources.models.len() != values::FRONTEND_PANEL_COUNT {
            return Err("Secondary requires its complete distinct archive catalog".into());
        }
        builder.cells.set_word(
            registration::group_address(Group::Secondary) + 0x24,
            values::FRONTEND_PANEL_COUNT as u32,
        )?;
        for ordinal in 0..values::FRONTEND_PANEL_COUNT {
            builder
                .resources
                .prepare_group_descriptor(Group::Secondary, ordinal as u8)?;
        }
        Ok(Self {
            builder,
            group: PointerGroup {
                enabled: 0,
                blocks_input: 0,
                links: Links::from_source(None, None, BTreeMap::new())?,
                dwell: None,
                selected: None,
                hovered: None,
                key_target,
            },
            failed: false,
            resume: None,
            custom: None,
            tutorial: None,
            save_browser: None,
            board_selector: None,
            profiles: None,
            frontend_prompt: None,
            statistics: None,
            mode_menu: None,
            save_name: None,
            registration: None,
            confirmation: None,
            session_browser: None,
        })
    }
    pub fn group(&self) -> &PointerGroup {
        &self.group
    }
    pub fn failed(&self) -> bool {
        self.failed
    }
    pub fn require_complete(&self) -> Result<(), String> {
        Err("Secondary graph lacks later specialized owners and process/resource adoption".into())
    }
    fn admit(&self, ordinal: usize) -> Result<(), String> {
        if self.failed || self.group.links.len() != ordinal {
            return Err("Secondary constructor cannot skip, replay, or follow failure".into());
        }
        Ok(())
    }
    fn register(group: &mut PointerGroup, owner: &mut PanelOwner) -> Result<(), String> {
        if owner.panel.group != Group::Secondary {
            return Err("Secondary requires its own panel group".into());
        }
        owner.register_in_group(group)
    }
}
/// Descriptor rows come from supplied resources. Text and asset names remain
/// owned by that resource source; the constructor does not embed game wording.
pub struct ActionResource<'a> {
    pub region: &'a str,
    pub identifier: u32,
    pub rgb: [u8; 3],
}
pub struct Action {
    pub visual: Visual,
    pub rgb: [u8; 3],
}
impl Action {
    fn new(rgb: [u8; 3]) -> Self {
        Self {
            visual: Visual::normal_fields(),
            rgb,
        }
    }
    fn initialize(
        &mut self,
        bounds: [f32; 4],
        fonts: &mut Fonts,
        id: u32,
        font: u32,
    ) -> Result<(), String> {
        self.visual.initialize442600(bounds)?;
        self.visual.caption_identifier442960(fonts, id)?;
        self.visual.scalars.insert(0x13c, 3);
        self.visual.caption.set_font(fonts, font)?;
        self.visual.caption.padding = 0;
        self.visual.caption.style440650(
            values::PANEL_CENTER_STYLE,
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        Ok(())
    }
    pub fn disabled(&self) -> bool {
        self.visual.scalars.get(&0x333).copied() == Some(1)
    }
    pub fn set_disabled(&mut self, disabled: bool) {
        self.visual.scalars.insert(0x333, u32::from(disabled));
        if disabled {
            self.visual.scalars.insert(0x335, 0);
        }
    }
    pub fn background(&self) -> Result<Vec<openmt2001::ui_button::Primitive>, String> {
        let flag = |offset| self.visual.scalars.get(&offset).copied().unwrap_or(0) != 0;
        openmt2001::ui_button::background(
            self.visual.caption.bounds,
            self.rgb,
            openmt2001::ui_button::State {
                flag_330: flag(0x330),
                flag_333: flag(0x333),
                flag_334: flag(0x334),
                flag_335: flag(0x335),
            },
        )
    }
}
#[path = "resume_construction.rs"]
pub(crate) mod resume_construction;
#[cfg(test)]
#[path = "secondary_construction_tests.rs"]
mod tests;

#[path = "frontend_confirmation_construction.rs"]
pub(crate) mod frontend_confirmation_construction;

#[path = "frontend_registration_construction.rs"]
pub(crate) mod frontend_registration_construction;
#[path = "frontend_text.rs"]
pub(crate) mod frontend_text;

#[path = "frontend_save_name_construction.rs"]
pub(crate) mod frontend_save_name_construction;

#[path = "frontend_mode_construction.rs"]
pub(crate) mod frontend_mode_construction;

#[path = "frontend_stats_construction.rs"]
pub(crate) mod frontend_stats_construction;

#[path = "frontend_prompt_construction.rs"]
pub(crate) mod frontend_prompt_construction;
#[path = "session_browser_construction.rs"]
pub(crate) mod session_browser_construction;

#[path = "frontend_profile_construction.rs"]
pub(crate) mod frontend_profile_construction;

#[path = "frontend_board_construction.rs"]
pub(crate) mod frontend_board_construction;

#[path = "frontend_rich_ops.rs"]
pub(crate) mod frontend_rich_ops;
#[path = "frontend_save_browser_construction.rs"]
pub(crate) mod frontend_save_browser_construction;

#[path = "frontend_scenario_content.rs"]
pub(crate) mod frontend_scenario_content;
#[path = "frontend_tutorial_construction.rs"]
pub(crate) mod frontend_tutorial_construction;

#[path = "frontend_custom_construction.rs"]
pub(crate) mod frontend_custom_construction;
