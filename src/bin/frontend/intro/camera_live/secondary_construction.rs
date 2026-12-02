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
    session_browser: Option<session_browser_construction::SessionBrowser>,
    host_setup: Option<host_setup_construction::HostSetup>,
    lobby: Option<lobby_construction::Lobby>,
    front_hub: Option<front_hub_construction::FrontHub>,
    settings_hub: Option<settings_hub_construction::SettingsHub>,
    audio_settings: Option<audio_settings_construction::AudioSettings>,
    gameplay_settings: Option<gameplay_settings_construction::GameplaySettings>,
    graphics_settings: Option<graphics_settings_construction::GraphicsSettings>,
    scenario_selector: Option<scenario_selector_construction::ScenarioSelector>,
    token_player: Option<token_player_construction::TokenPlayer>,
    save_browser: Option<save_browser_construction::SaveBrowser>,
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
            session_browser: None,
            host_setup: None,
            lobby: None,
            front_hub: None,
            settings_hub: None,
            audio_settings: None,
            gameplay_settings: None,
            graphics_settings: None,
            scenario_selector: None,
            token_player: None,
            save_browser: None,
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

#[path = "session_browser_construction.rs"]
pub(crate) mod session_browser_construction;

#[path = "host_setup_construction.rs"]
pub(crate) mod host_setup_construction;

#[path = "lobby_construction.rs"]
pub(crate) mod lobby_construction;

#[path = "front_hub_construction.rs"]
pub(crate) mod front_hub_construction;

#[path = "settings_hub_construction.rs"]
pub(crate) mod settings_hub_construction;

#[path = "audio_settings_construction.rs"]
pub(crate) mod audio_settings_construction;

#[path = "gameplay_settings_construction.rs"]
pub(crate) mod gameplay_settings_construction;

#[path = "graphics_settings_construction.rs"]
pub(crate) mod graphics_settings_construction;

#[path = "scenario_selector_construction.rs"]
pub(crate) mod scenario_selector_construction;

#[path = "token_player_construction.rs"]
pub(crate) mod token_player_construction;

#[path = "save_browser_construction.rs"]
pub(crate) mod save_browser_construction;
