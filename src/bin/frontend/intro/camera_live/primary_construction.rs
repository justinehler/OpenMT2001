//! Move-only containing Primary construction with typed layouts admitted only
//! at their original registration slots. Process graph/resource adoption is separate.
use super::super::{
    case_zero_text::Fonts,
    group_dispatch::{Link, Links},
    ui_graph::{self, LegendRow, PointerGroup, ReportInputs, WidgetId, WidgetKind},
};
use super::*;
use openmt2001::gameplay_values::panels as values;

const D: u32 = 0x574488;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Descriptors,
    ConstructingWorld,
    AwaitingVoting,
    ConstructingVoting,
    AwaitingEventList,
    ConstructingEventList,
    AwaitingChat,
    ConstructingChat,
    AwaitingBuildManager,
    ConstructingBuildManager,
    AwaitingLocator,
    ConstructingBusinessReports,
    AwaitingCards,
    Failed,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Group,
    Descriptor(u8),
    WorldConstructor,
    Bind,
    DescriptorReset,
    Label(u32),
    LayoutReturned,
    Bound,
    Registered,
    Count,
    Show,
    Hide,
    Message,
}

/// Embedded descriptor has no model and no initialized model definition.
/// It is a real non-null descriptor, distinct from a null bind argument.
pub struct WorldDescriptor {
    pub reference: Option<PanelId>,
    pub position: [f32; 3],
    pub frame: u16,
    pub alpha: u8,
}
pub struct Label {
    pub id: WidgetId,
    pub row: LegendRow,
    pub text: Text,
    pub x: Vec<Option<i16>>,
}
pub struct World {
    pub panel: ui_graph::Panel,
    pub descriptor: WorldDescriptor,
    pub bounds: [f32; 4],
    pub caption: Text,
    pub labels: Vec<Box<Label>>,
    /// Embedded title and two auxiliary Text subobjects are separate from
    /// the dynamically appended child list.
    pub embedded: [Text; 3],
    pub row_count: usize,
    pub mode: u32,
    pub show_rows: u8,
    pub messages: u32,
    pub marker_image: u32,
    pub icon_positions: [&'static [[f32; 2]]; 6],
    pub colors: [u32; 600],
}

fn rows(input: &ReportInputs) -> Result<Vec<LegendRow>, String> {
    input
        .properties
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            ((p.active == 1 && p.excluded & 1 == 0) || *i == values::WORLD_ALWAYS_LABEL_CATEGORY)
                && p.title <= values::WORLD_LAST_LABEL_TITLE
        })
        .map(|(category, p)| {
            let title =
                usize::try_from(p.title).map_err(|_| "D label before-table title unavailable")?;
            let caption = input
                .titles
                .get(title)
                .ok_or("D label title mapping absent")?
                .wrapping_add(1);
            Ok(LegendRow {
                category,
                title: p.title,
                caption,
            })
        })
        .collect()
}

pub struct Primary {
    builder: Builder,
    phase: Phase,
    world: Option<World>,
    voting: Option<voting_construction::Voting>,
    clock: Option<clock_construction::Clock>,
    bottom: Option<bottom_construction::Bottom>,
    comparison: Option<comparison_construction::Comparison>,
    event_list: Option<event_list_construction::EventList>,
    chat: Option<chat_construction::Chat>,
    build_manager: Option<build_construction::BuildManager>,
    business_reports: Option<business_reports_construction::BusinessReports>,
    city_notice: Option<city_notice_construction::CityNotice>,
    auction_notice: Option<auction_notice_construction::AuctionNotice>,
    console: Option<console_construction::Console>,
    locator: Option<locator_construction::Locator>,
    city: Option<city_construction::City>,
    current_chat: Option<PanelId>,
    cards: Option<cards_construction::Cards>,
    prompt: Option<prompt_construction::Prompt>,
    retained: Option<Primitives>,
    navigator: Option<navigator_transfer::Navigator>,
    main: Option<main_transfer::Main>,
    group: Option<PointerGroup>,
    events: Vec<Event>,
}
impl Primary {
    /// Own the actual parsed catalog, once. Descriptor copies follow catalog
    /// ordinal order, independently of the later panel registration order.
    pub fn new(data: Arc<ConstructionData>, models: Vec<CpuModel>) -> Result<Self, String> {
        let mut builder = Builder::new(Cells::interface_birth(), data);
        init::group43c570(
            &mut builder.cells,
            registration::group_address(Group::Primary),
        )?;
        for model in models {
            builder
                .resources
                .insert_unbound_model(&builder.data.models, model)?;
        }
        let count = registration::PRIMARY
            .iter()
            .filter(|e| matches!(e.descriptor, registration::Descriptor::Model(_)))
            .count();
        if builder.resources.models.len() != count {
            return Err(
                "Primary requires the complete distinct model catalog before binding D".into(),
            );
        }
        let mut events = vec![Event::Group];
        for ordinal in 0..count {
            builder
                .resources
                .prepare_primary_descriptor(ordinal as u8)?;
            events.push(Event::Descriptor(ordinal as u8));
        }
        builder.cells.set_word(
            registration::group_address(Group::Primary) + 0x24,
            count as u32,
        )?;
        Ok(Self {
            builder,
            phase: Phase::Descriptors,
            world: None,
            voting: None,
            clock: None,
            bottom: None,
            comparison: None,
            event_list: None,
            chat: None,
            build_manager: None,
            business_reports: None,
            city_notice: None,
            auction_notice: None,
            console: None,
            locator: None,
            city: None,
            current_chat: None,
            cards: None,
            prompt: None,
            retained: None,
            navigator: None,
            main: None,
            group: None,
            events,
        })
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn events(&self) -> &[Event] {
        &self.events
    }
    pub fn world(&self) -> Option<&World> {
        self.world.as_ref()
    }
    pub fn group(&self) -> Option<&PointerGroup> {
        self.group.as_ref()
    }
    pub fn require_complete(&self) -> Result<(), String> {
        Err("Primary layouts do not complete shared-resource/host/render adoption or the process graph installation".into())
    }
    /// Failures retain every reached Text/descriptor owner and disallow replay.
    pub fn construct_world(
        &mut self,
        input: &ReportInputs,
        colors: [u32; 600],
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.phase != Phase::Descriptors {
            return Err("D construction cannot replay".into());
        }
        self.phase = Phase::ConstructingWorld;
        let result = self.world_inner(input, colors, fonts);
        self.phase = if result.is_ok() {
            Phase::AwaitingVoting
        } else {
            Phase::Failed
        };
        result
    }
    fn world_inner(
        &mut self,
        input: &ReportInputs,
        colors: [u32; 600],
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        let b = &mut self.builder;
        b.admit_span(D, 0xdf8)?;
        b.panel(D)?;
        b.spans.insert(D, 0xdf8);
        let caption = super::super::case_zero_factories::text_owner(&b.cells, D + 0x188)?;
        let embedded = std::array::from_fn(|_| Text::normal_fields());
        let descriptor = WorldDescriptor {
            reference: None,
            position: [0.; 3],
            frame: 0,
            alpha: u8::MAX,
        };
        // Static descriptor birth has a null model; bind preserves its typed
        // identity rather than fabricating a pointer in panel+37c.
        b.bind_descriptor_prefix(D, DescriptorIdentity::EmbeddedD, None, Group::Primary)?;
        self.events
            .extend([Event::WorldConstructor, Event::Bind, Event::DescriptorReset]);
        let c = &b.cells;
        self.world = Some(World {
            bounds: values::WORLD_FRAME_BOUNDS,
            panel: ui_graph::Panel {
                group: Group::Primary,
                requested: c.byte(D + 0x345)?,
                moving: c.byte(D + 0x344)?,
                seeking: c.byte(D + 0x347)?,
                draw_enabled: c.byte(D + 0x348)?,
                force_show: c.byte(D + 0x185)?,
                independent: c.byte(D + 0x34e)?,
                block34c: c.byte(D + 0x34c)?,
                disabled1d: c.byte(D + 0x1d)?,
                node_shown1c: c.byte(D + 0x1c)?,
                promote34b: c.byte(D + 0x34b)?,
                block34d: c.byte(D + 0x34d)?,
                f_pointer: None,
                children: Vec::new(),
                frame_count: c.word(D + 0x178)? as i32,
                target: c.word(D + 0x17c)? as i32,
                transition_end: c.word(D + 0x180)? as i32,
                frame: descriptor.frame,
                position: [descriptor.position[0], descriptor.position[1]],
                velocity: [c.float(D + 0x364)?, c.float(D + 0x368)?],
                main_region: None,
                alpha: descriptor.alpha,
                fading: c.byte(D + 0x349)?,
                fade_step: c.byte(D + 0x34a)? as i8,
            },
            descriptor,
            caption,
            labels: Vec::new(),
            embedded,
            row_count: 0,
            mode: c.word(D + 0x4a8)?,
            show_rows: c.byte(D + 0xde8)?,
            messages: c.word(0x560b14)?,
            marker_image: values::WORLD_MARKER_IMAGE,
            icon_positions: values::WORLD_ICON_POSITIONS,
            colors,
        });
        for row in rows(input)? {
            let w = self.world.as_mut().unwrap();
            let key = w.labels.len() as u32;
            let id = WidgetId {
                panel: PanelId::D,
                kind: WidgetKind::WorldLabel(key),
            };
            let mut text = Text::normal_fields();
            text.bounds = values::WORLD_LABEL_BOUNDS; // create title's slot04 is RET
            w.labels.push(Box::new(Label {
                id,
                row,
                text,
                x: Vec::new(),
            }));
            w.panel.children.push(id);
            self.events.push(Event::Label(key));
            let label = w.labels.last_mut().unwrap();
            label
                .text
                .identifier441220_unaligned(fonts, label.row.caption, &mut label.x)?;
            label.text.colors[..label.text.group.count as usize].fill(0);
            label.text.set_font(fonts, 0)?;
            w.row_count += 1;
        }
        self.events.push(Event::LayoutReturned);
        b.cells.set_byte(D + 0x184, 1)?;
        b.panels.get_mut(&D).unwrap().phase = super::Phase::Bound;
        self.events.push(Event::Bound);
        registration::promote(&mut b.cells, Group::Primary, D)?;
        self.events.push(Event::Registered);
        let g = registration::group_address(Group::Primary);
        b.cells
            .set_word(g + 0x24, b.cells.word(g + 0x24)?.wrapping_add(1))?;
        self.events.push(Event::Count);
        // At this frontier D is the only registered node. Transfer links and
        // panel to typed ownership; no second mutable raw authority is exposed.
        if b.cells.word(g + 8)? != D
            || b.cells.word(g + 12)? != D
            || b.cells.word(D + 0x380)? != 0
            || b.cells.word(D + 0x384)? != 0
        {
            return Err("D first registration topology differs".into());
        }
        self.group = Some(PointerGroup {
            enabled: b.cells.byte(g + 5)?,
            blocks_input: b.cells.byte(g + 4)?,
            links: Links::from_source(
                Some(PanelId::D),
                Some(PanelId::D),
                BTreeMap::from([(
                    PanelId::D,
                    Link {
                        next: None,
                        previous: None,
                    },
                )]),
            )?,
            dwell: None,
            selected: None,
            hovered: None,
            key_target: None,
        });
        Ok(())
    }
    /// D's independent descriptor makes the common transition immediate.
    /// Retain and refill the allocated Text objects; never replace them with
    /// a caption-only projection or silently grow the original allocation.
    pub fn show_world(
        &mut self,
        input: &ReportInputs,
        fonts: &mut Fonts,
        media_dispatch_blocked: u8,
    ) -> Result<(), String> {
        if self.phase == Phase::Failed || self.group.is_none() {
            return Err("D visibility requires registered construction".into());
        }
        let w = self.world.as_mut().unwrap();
        if w.panel.requested != 0 && w.panel.force_show == 0 {
            return Ok(());
        }
        let next = rows(input)?;
        if next.len() > w.labels.len() {
            return Err("D refresh exceeds constructed label owners".into());
        }
        w.panel.requested = 1;
        w.panel.moving = 1;
        for (i, b) in input.buildings.iter().enumerate() {
            if b.active != 0 {
                w.colors[i] = b.owner_color.unwrap_or(values::WORLD_UNOWNED_COLOR);
            }
        }
        w.row_count = 0;
        for (label, row) in w.labels.iter_mut().zip(next) {
            // Native refresh changes text only, retaining original row metadata.
            let result = label.text.reset_unaligned(&mut label.x).and_then(|()| {
                label
                    .text
                    .identifier441220_unaligned(fonts, row.caption, &mut label.x)
            });
            if let Err(error) = result {
                self.phase = Phase::Failed;
                return Err(error);
            }
            w.row_count += 1;
        }
        self.events.push(Event::Show);
        w.panel.moving = 0;
        self.phase11_world(media_dispatch_blocked)?;
        Ok(())
    }
    pub fn hide_world(&mut self, input: &ReportInputs) -> Result<(), String> {
        if self.phase == Phase::Failed || self.group.is_none() {
            return Err("D visibility requires registered construction".into());
        }
        let w = self.world.as_mut().unwrap();
        if w.panel.requested != 0 {
            w.panel.requested = 0;
            for (i, b) in input.buildings.iter().enumerate() {
                if b.active != 0 {
                    w.colors[i] = values::WORLD_CLEAR_COLOR;
                }
            }
            let group = self.group.as_mut().unwrap();
            if group.selected.is_some_and(|id| id.panel == PanelId::D) {
                group.selected = None;
            }
            self.events.push(Event::Hide);
        }
        w.panel.moving = 0;
        Ok(())
    }
    ///42a6d0 does not clear the global message counter, labels or colors.
    pub fn reset_world(&mut self) -> Result<(), String> {
        if self.phase == Phase::Failed || self.group.is_none() {
            return Err("D reset requires registered construction".into());
        }
        let world = self.world.as_mut().unwrap();
        world.mode = 0;
        world.show_rows = 1;
        Ok(())
    }
    pub fn phase11_world(&mut self, media_dispatch_blocked: u8) -> Result<(), String> {
        if self.phase == Phase::Failed || self.group.is_none() {
            return Err("D event requires registered construction".into());
        }
        let w = self.world.as_mut().unwrap();
        if w.panel.requested != 0
            && w.panel.draw_enabled != 0
            && w.panel.block34c == 0
            && media_dispatch_blocked == 0
        {
            w.messages = w.messages.wrapping_add(1);
            self.events.push(Event::Message);
            // The appended Text phase handler is RET; no invented callback.
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "primary_construction_tests.rs"]
mod tests;

#[path = "auction_notice_construction.rs"]
pub(crate) mod auction_notice_construction;
#[path = "city_notice_construction.rs"]
pub(crate) mod city_notice_construction;
#[path = "console_construction.rs"]
pub(crate) mod console_construction;
#[path = "typed_panel.rs"]
pub(crate) mod typed_panel;
#[path = "voting_construction.rs"]
pub(crate) mod voting_construction;

impl Primary {
    /// Register only a completed layout at the next actual containing slot.
    /// Standalone later layouts can be retained, but cannot fill missing slots.
    pub fn register_panel(&mut self, owner: &mut typed_panel::PanelOwner) -> Result<(), String> {
        let group = self.group.as_mut().ok_or("D must register first")?;
        let next = registration::PRIMARY
            .get(group.links.len())
            .ok_or("Primary is full")?;
        if next.id != owner.id || !owner.layout_complete() {
            return Err("Primary registration requires completed next slot".into());
        }
        group.links.register(owner.id)?;
        owner.mark_registered()
    }
    pub fn voting(&self) -> Option<&voting_construction::Voting> {
        self.voting.as_ref()
    }
    pub fn construct_voting(
        &mut self,
        fonts: &mut Fonts,
        images: [super::super::visual_construction::ImageRef; 4],
    ) -> Result<(), String> {
        if self.phase != Phase::AwaitingVoting {
            return Err("Voting construction cannot replay or skip D".into());
        }
        self.phase = Phase::ConstructingVoting;
        let result = (|| {
            self.voting = Some(voting_construction::Voting::begin(&mut self.builder)?);
            let voting = self.voting.as_mut().unwrap();
            voting.layout(&mut self.builder, fonts, images)?;
            let group = self.group.as_mut().ok_or("D must register first")?;
            if registration::PRIMARY[group.links.len()].id != voting.owner.id {
                return Err("Voting registration order".into());
            }
            group.links.register(voting.owner.id)?;
            voting.owner.mark_registered()?;
            Ok(())
        })();
        self.phase = if result.is_ok() {
            Phase::AwaitingEventList
        } else {
            Phase::Failed
        };
        result
    }
    pub fn show_voting(&mut self, fonts: &mut Fonts, mode: u32) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary construction failed".into());
        }
        let result = self
            .voting
            .as_mut()
            .ok_or("Voting absent")?
            .show(fonts, mode);
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn hide_voting(&mut self) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary construction failed".into());
        }
        self.voting
            .as_mut()
            .ok_or("Voting absent")?
            .hide(self.group.as_mut().ok_or("Primary group absent")?)
    }
}
#[path = "clock_construction.rs"]
pub(crate) mod clock_construction;

#[path = "bottom_construction.rs"]
pub(crate) mod bottom_construction;

#[path = "event_list_construction.rs"]
pub(crate) mod event_list_construction;
impl Primary {
    pub fn event_list(&self) -> Option<&event_list_construction::EventList> {
        self.event_list.as_ref()
    }
    pub fn construct_event_list(&mut self, fonts: &mut Fonts) -> Result<(), String> {
        if self.phase != Phase::AwaitingEventList {
            return Err("Event List construction cannot replay or skip Voting".into());
        }
        self.phase = Phase::ConstructingEventList;
        let result = (|| {
            self.event_list = Some(event_list_construction::EventList::begin(
                &mut self.builder,
            )?);
            let list = self.event_list.as_mut().unwrap();
            list.layout(&mut self.builder, fonts)?;
            let group = self.group.as_mut().ok_or("Primary absent")?;
            if registration::PRIMARY[group.links.len()].id != list.owner.id {
                return Err("Event List registration order".into());
            }
            group.links.register(list.owner.id)?;
            list.owner.mark_registered()
        })();
        self.phase = if result.is_ok() {
            Phase::AwaitingChat
        } else {
            Phase::Failed
        };
        result
    }
    pub fn show_event_list(&mut self) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        self.event_list.as_mut().ok_or("Event List absent")?.show()
    }
    pub fn hide_event_list(&mut self) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        self.event_list
            .as_mut()
            .ok_or("Event List absent")?
            .hide(self.group.as_mut().ok_or("Primary absent")?)
    }
}

#[path = "chat_construction.rs"]
pub(crate) mod chat_construction;
impl Primary {
    pub fn chat(&self) -> Option<&chat_construction::Chat> {
        self.chat.as_ref()
    }
    pub fn current_chat(&self) -> Option<PanelId> {
        self.current_chat
    }
    pub fn construct_chat(
        &mut self,
        fonts: &mut Fonts,
        images: [[super::super::visual_construction::ImageRef; 3]; 2],
    ) -> Result<(), String> {
        if self.phase != Phase::AwaitingChat {
            return Err("Chat construction cannot replay or skip Event List".into());
        }
        self.phase = Phase::ConstructingChat;
        let result = (|| {
            self.chat = Some(chat_construction::Chat::begin(&mut self.builder)?);
            let chat = self.chat.as_mut().unwrap();
            chat.layout(&mut self.builder, fonts, images)?;
            self.current_chat = Some(chat.owner.id);
            let group = self.group.as_mut().ok_or("Primary absent")?;
            if registration::PRIMARY[group.links.len()].id != chat.owner.id {
                return Err("Chat registration order".into());
            }
            group.links.register(chat.owner.id)?;
            chat.owner.mark_registered()
        })();
        self.phase = if result.is_ok() {
            Phase::AwaitingBuildManager
        } else {
            Phase::Failed
        };
        result
    }
    pub fn show_chat(
        &mut self,
        host: &mut impl chat_construction::Host,
        players: &[chat_construction::Player],
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self.chat.as_mut().ok_or("Chat absent")?.show(
            self.group.as_mut().ok_or("Primary absent")?,
            host,
            players,
            fonts,
        );
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn hide_chat(
        &mut self,
        host: &mut impl chat_construction::Host,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self.chat.as_mut().ok_or("Chat absent")?.hide(
            self.group.as_mut().ok_or("Primary absent")?,
            host,
            fonts,
        );
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
}

impl Primary {
    pub fn reset_voting(&mut self) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        self.voting.as_mut().ok_or("Voting absent")?.reset()
    }
    pub fn reset_event_list(&mut self) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        self.event_list.as_mut().ok_or("Event List absent")?.reset()
    }
    pub fn reset_chat(&mut self, fonts: &mut Fonts, height_sample: &[u8]) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self
            .chat
            .as_mut()
            .ok_or("Chat absent")?
            .reset(fonts, height_sample);
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
}
#[path = "comparison_construction.rs"]
pub(crate) mod comparison_construction;

#[path = "build_construction.rs"]
pub(crate) mod build_construction;

#[path = "business_reports_construction.rs"]
pub(crate) mod business_reports_construction;
#[path = "locator_construction.rs"]
pub(crate) mod locator_construction;

#[path = "city_construction.rs"]
pub(crate) mod city_construction;

#[path = "cards_construction.rs"]
pub(crate) mod cards_construction;

#[path = "prompt_construction.rs"]
pub(crate) mod prompt_construction;

#[path = "navigator_transfer.rs"]
pub(crate) mod navigator_transfer;

#[path = "main_transfer.rs"]
pub(crate) mod main_transfer;

#[cfg(test)]
#[path = "primary_chain_tests.rs"]
mod chain_tests;
