//! The game Session (moved from the binary's `fresh_city`, #99).
//! Retained fresh-city host adapter for level startup, roster, local commands
//! and session dispatch. Unbound gameplay and presentation work stays explicit.
use crate::content_path::ContentPath as _;
use crate::{
    business_binding, business_pool, economy, level_script, level_startup, lua4::Value, map_script,
};
use std::path::Path;
pub mod business_operations;
pub mod cards;
mod connected_messages;
pub mod custom;
pub mod property;
mod reactivation;
pub mod restore;
pub mod result;
pub mod scenarios;
pub mod tick;
mod tutorial_announcement;

/// Drop a player message addressed to a remote network slot when this session
/// has no network connection, logging once per process.
pub(super) fn drop_offline_network_recipient(slot: usize, packet: &crate::player_messages::Packet) {
    static LOGGED: std::sync::Once = std::sync::Once::new();
    let kind = u32::from_le_bytes([packet[4], packet[5], packet[6], packet[7]]);
    LOGGED.call_once(|| {
        eprintln!(
            "Dropping undeliverable offline player message for network recipient slot {slot} (kind {kind}); no network connection is active."
        );
    });
}

/// Original4a6830 AI names resolve the descriptor's localized string ID.
pub fn character_names(
    image: &crate::pe::PeImage<'_>,
    language: &Path,
) -> Result<[Vec<u8>; 10], String> {
    let offsets = crate::stall::read(
        language.content_join("tycoon.off"),
        crate::stall_site!("scenario/audio file read"),
    )
    .map_err(|e| e.to_string())?;
    let text = crate::stall::read(
        language.content_join("tycoon.bin"),
        crate::stall_site!("scenario/audio file read"),
    )
    .map_err(|e| e.to_string())?;
    if !offsets.len().is_multiple_of(2) {
        return Err("partial language length".into());
    }
    let mut strings = Vec::new();
    let mut at = 0;
    for bytes in offsets.as_chunks::<2>().0 {
        let end = at + usize::from(u16::from_le_bytes(*bytes));
        strings.push(text.get(at..end).ok_or("language entry outside text")?);
        at = end;
    }
    if at != text.len() {
        return Err("language lengths do not cover text".into());
    }
    match image
        .character_name_bindings()
        .and_then(|bindings| bindings.decode(&strings))
    {
        Ok(names) => Ok(names),
        Err(error) => {
            crate::content_notice::once(crate::content_notice::Feature::CharacterNames, &error);
            Ok(std::array::from_fn(|_| Vec::new()))
        }
    }
}

/// Host policy is explicit because unspecified original stack bytes and seed
/// selection must not be presented as recovered deterministic defaults.
pub struct Policy {
    pub seed: u32,
    pub auxiliary_prior_bytes: [u8; 0x11c],
}
pub struct Inputs<'a, 'data> {
    /// Native hosts provide original ambient locators before script binding.
    /// Explicitly headless hosts may omit renderer tree state.
    pub tree_locators: Option<Vec<[f32; 3]>>,
    pub image: &'a crate::pe::PeImage<'data>,
    pub board: &'a crate::board::Board,
    pub file: &'a crate::build_file::BuildFile<'data>,
    pub people: crate::people::PeopleModels<'data>,
    pub vehicle_models: crate::traffic::road::models::Models<'data>,
    pub transport_models: crate::traffic::models::Models<'data>,
    pub road_routes: Vec<u8>,
    pub scripts: &'a Path,
    pub parameters: &'a str,
    pub era_styles: [crate::building_styles::Styles; 8],
    pub timetable: &'a str,
    pub scenario: &'a str,
    pub difficulty: i32,
    pub selected_character: usize,
    pub profile_name: &'a [u8],
    pub character_names: &'a [Vec<u8>; 10],
}
/// Materialize cumulative era banks. Original 0x480660 applies files in order;
/// 0x4bc860 leaves earlier settings intact when a file is absent.
pub fn load_era_styles(directory: &Path) -> Result<[crate::building_styles::Styles; 8], String> {
    let mut current = crate::building_styles::Styles::default();
    let mut banks = Vec::with_capacity(8);
    for year in (1930..=2000).step_by(10) {
        let path = directory.content_join(format!("{year}.prm"));
        match crate::stall::read_to_string(&path, crate::stall_site!("scenario/audio file read")) {
            Ok(text) => current
                .apply_parameters(&text)
                .map_err(|error| format!("{}: {error}", path.display()))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
            Err(error) => return Err(error.to_string()),
        }
        banks.push(current.clone());
    }
    banks
        .try_into()
        .map_err(|_| "original era style bank size mismatch".into())
}
// The Skirmish launch moved into the library (#99).
pub use crate::skirmish::launch::SkirmishLaunch;

/// Original 499160 selects the single-player option; 4956c0 resets it
/// before tutorials and 4a5c50 resets it on entering network setup.
pub fn fresh_session_option_word(level: u32, custom: bool, skirmish: bool, network: bool) -> u32 {
    if network {
        0
    } else if custom {
        3
    } else if skirmish {
        1
    } else if level == 400002 {
        2
    } else {
        0
    }
}

pub struct Session<'data> {
    pub connected: Option<crate::network::SessionLink>,
    pub building_styles: crate::building_styles::Styles,
    pub era_styles: [crate::building_styles::Styles; 8],
    pub player_style_indices: Option<[i32; 6]>,
    pub difficulty: usize,
    /// Original level object+85c.48d439 leaves this zero for mode2 normal
    /// scenarios; tutorial modes1/7 set it to one. Retain the byte because
    ///48dbf0 tests nonzero while48dc40 tests equality with one.
    pub tutorial_state: u8,
    /// Original level manager and selected record, from GAMESTART registrations.
    pub catalog: crate::level_catalog::Catalog,
    /// Retained source provenance; cold loads restore materialized state, never replay a map.
    pub skirmish_map: Option<crate::skirmish_maps::MapIdentity>,
    /// V2-owned profile path, attached by the host after profile selection.
    pub campaign_profile: Option<std::path::PathBuf>,
    /// Original68b478=-1; offline startup does not register450410.
    pub network_command_timer: Option<usize>,
    pub setup: Option<crate::singleplayer_setup::Setup>,
    // Keep the city records off the stack when Session moves through startup
    // and preview Results on small event/test thread stacks.
    pub world: Box<level_startup::World>,
    pub scripts: level_startup::Scripts,
    pub models: crate::building_models::Models,
    pub people: crate::people::PeopleModels<'data>,
    pub resident_models: [economy::ResidentModelBinding; 32],
    pub hooks: Hooks,
    pub policy: Policy,
    pub roster: level_startup::Roster,
    pub random_registry: crate::player_manager::RandomRegistry,
    /// Original 0x93aee8 script Random.ZeroTo stream, cold-seeded because
    /// original saves do not serialize the process RNG state.
    pub script_random_state: u32,
    /// Original 0x617610 procedural-city stream, independent of script random.
    pub procedural_random_state: u32,
    /// Original 0x8b06e8 result-credit shuffle stream, separate from scripts.
    pub credit_random_state: u32,
    /// Original 0x68c028 particle stream, initialized with other process RNG nodes.
    pub particle_random_state: u32,
    /// Original940cf8 stream and4eb500 dust pool, independent of fireworks.
    pub demolition_effects: crate::demolition_effect::Manager,
    pub demolition_points: Vec<crate::demolition_effect::Point>,
    /// Original builder560a08 stream, independent of the script/process RNG.
    pub build_random_state: u32,
    pub window_texture: crate::window_texture::WindowTexture,
    pub pulse_lights: crate::pulse_lights::PulseLights,
    pub chimney_smoke: crate::chimney_smoke::Smoke,
    pub allocation_next: u32,
    pub static_rng_tail_next: u32,
    pub event_cards: crate::event_cards::Deck,
    pub population: crate::level_runtime::Population,
    pub history: crate::player_history::State,
    pub road_traffic: crate::traffic::road::runtime::RoadTraffic,
    pub vehicle_models: crate::traffic::road::models::Models<'data>,
    pub transport_models: crate::traffic::models::Models<'data>,
    pub transport: crate::traffic::scene::Scene,
    pub train_routes: [crate::traffic::RouteGeometry; 8],
    pub road_routes: Vec<u8>,
    pub live_commands: crate::live_commands::Queue,
    /// Rival opening notices produced synchronously by native saved-action replay.
    pub restored_notices: crate::notifications::Queue,
    /// Retained when loading without a presentation companion, until a Host attaches.
    restored_presentation: Vec<restore::Presentation>,
    pub building_selection: [u32; 2],
    /// Exact original presentation records, retained while headless.
    pub saved_cameras: Option<[[u8; 196]; 2]>,
    pub saved_player_metadata: [[u8; 48]; 6],
    /// Raw original 0x8fca9c, retained independently of logic/UI modes.
    pub session_option_word: u32,
    /// Loaded clock mode (0x822d30), also marks a restored session.
    pub saved_logic_mode: Option<u32>,
    /// Host script directory retained for the original load-mode AI replay.
    pub script_directory: std::path::PathBuf,
    pub result_presentation: Option<result::ResultPresentation>,
}

struct CatalogLaunchOptions<'a> {
    supplied_catalog: Option<crate::level_catalog::Catalog>,
    profile_path: Option<std::path::PathBuf>,
    style: Option<&'a crate::board_style::Style>,
    compatibility: crate::compatibility::Mode,
    skirmish: Option<SkirmishLaunch>,
    process: Option<crate::process_runtime::Handle>,
}

impl Default for CatalogLaunchOptions<'_> {
    fn default() -> Self {
        Self {
            supplied_catalog: None,
            profile_path: None,
            style: None,
            compatibility: crate::compatibility::Mode::StrictV14,
            skirmish: None,
            process: None,
        }
    }
}

pub struct CommandAssets<'a, 'data> {
    pub image: &'a crate::pe::PeImage<'data>,
    pub board: &'a crate::board::Board,
    pub file: &'a crate::build_file::BuildFile<'data>,
}
pub struct BuildInspection {
    pub total: f32,
    pub category_locked: bool,
    pub placement_allowed: bool,
    pub affordable: bool,
    pub preview: Option<crate::scene::SceneBuilding>,
    pub submitted: bool,
    pub command: crate::construction::Command,
}
/// None tells the frontend to leave planning through its ordinary close path.
pub type BuildReply = Result<Option<BuildInspection>, String>;
impl BuildInspection {
    pub fn allowed(&self) -> bool {
        self.acceptable() && self.affordable
    }
    /// The planner's Accept stays live for an unaffordable build: 424600
    /// asks 48a6d0 only when it is clicked, and that check queues the
    /// insufficient-cash modal instead of building.
    pub fn acceptable(&self) -> bool {
        accept_live(
            self.category_locked,
            self.placement_allowed,
            self.preview.is_some(),
        )
    }
    /// The planner submitted an otherwise acceptable build that 48a6d0 refused.
    pub fn refused_for_cash(&self) -> bool {
        refused_for_cash(self.submitted, self.acceptable(), self.affordable)
    }
}
fn accept_live(category_locked: bool, placement_allowed: bool, has_preview: bool) -> bool {
    !category_locked && placement_allowed && has_preview
}
fn refused_for_cash(submitted: bool, acceptable: bool, affordable: bool) -> bool {
    !submitted && acceptable && !affordable
}

/// A building's linked business, as [`Session::linked_business`] validated it.
pub enum LinkedBusiness<'a> {
    Apartment {
        business_slot: usize,
        name_text_id: u32,
        record: &'a [u8; 0x220],
        owner_character: Option<u32>,
    },
    Business {
        business_slot: usize,
        business_type: u32,
        name_text_id: u32,
        record: &'a [u8; 0x220],
        owner_character: Option<u32>,
    },
}

/// Catalog row of the special whole-group Hotel.
pub const HOTEL_BUSINESS_TYPE: u32 = 43;

/// Whether a retail or landscape business record (discriminator 0 or 2) agrees
/// with the building it is linked to and with its catalog row. The allocator
/// (4634c0) copies the discriminator from the catalog row's word at +0xc.
///
/// The Hotel (catalog row 43) is the exception to "the building kind equals
/// the discriminator": the planner only offers it under Residential and 4229f0
/// admits it as a kind 1 building (see `inspect_build`), while its catalog row
/// carries the retail word 0, so every Hotel record is a retail record inside
/// a residential building.
pub fn initialized_business_agrees(
    building_kind: u8,
    business_type: u32,
    business: &[u8],
    info: &[u8],
) -> bool {
    let expected_kind = if business_type == HOTEL_BUSINESS_TYPE {
        1
    } else {
        business[0]
    };
    building_kind == expected_kind && info[0xc..0x10] == business[..4]
}
impl<'data> Session<'data> {
    /// Native 4b3230 asks 445ca0 for each category's landlord account and
    /// reads that player's +150 character kind to pick its corner medallion.
    /// City-owned categories (owner byte zero) have no medallion.
    pub fn landlord_medallion_characters(&self) -> Result<[Option<u8>; 52], String> {
        let mut characters = [None; 52];
        for (character, category) in characters.iter_mut().zip(&self.world.categories) {
            let owner = usize::from(category[5]);
            if owner == 0 {
                continue;
            }
            let player = self
                .roster
                .manager
                .players
                .get(owner - 1)
                .ok_or("landlord medallion owner leaves roster")?;
            let kind = u32::from_le_bytes(player.bytes[0x150..0x154].try_into().unwrap());
            if kind >= 10 {
                return Err("landlord medallion character leaves original table".into());
            }
            *character = Some(kind as u8);
        }
        Ok(characters)
    }

    pub fn planning_exits(&self, category: usize) -> Result<bool, String> {
        let row = self
            .world
            .categories
            .get(category)
            .ok_or("build category outside city")?;
        let player = self
            .roster
            .manager
            .players
            .iter()
            .find(|p| p.reference == self.roster.status.current_player)
            .ok_or("build current player missing")?;
        Ok(crate::build_panel::controller_exits(
            row[0x6c],
            player.bytes[0x10] != 0,
        ))
    }

    /// Worker-side human planning route. None requests the ordinary interface
    /// transition, before inspecting or submitting a stale frontend form.
    pub fn plan_build(
        &mut self,
        request: &crate::build_panel::Request,
        assets: &CommandAssets<'_, '_>,
        submit: bool,
        event: impl FnMut(crate::live_commands::Event) -> Result<(), String>,
    ) -> BuildReply {
        self.clear_build_preview(assets.image)?;
        let category = usize::try_from(request.category).map_err(|_| "negative build category")?;
        if self.planning_exits(category)? {
            return Ok(None);
        }
        let result = if submit {
            self.submit_build_with_quote(request, assets, Some(request.displayed_quote), event)?
        } else {
            self.inspect_build(request, assets)?
        };
        // 0x424170 has no network descriptor. Keep connected admission
        // unchanged until peer-local planner state is modeled separately.
        if !result.submitted
            && self.connected.is_none()
            && let Some(preview) = &result.preview
        {
            let date = [
                self.world.clock.calendar[2] as u8,
                self.world.clock.calendar[1] as u8,
            ];
            let city = &mut self.world.city;
            crate::construction_preview::reserve_scene(
                &mut city.categories,
                &mut city.buildings,
                &result.command,
                preview,
                &city.building_parameters,
                date,
            )?;
            self.refresh_preview_bounds(category)?;
        }
        Ok(Some(result))
    }

    pub fn clear_build_preview(&mut self, image: &crate::pe::PeImage<'_>) -> Result<(), String> {
        if let Some(record) = crate::construction_preview::take(
            &mut self.world.city.categories,
            &mut self.world.city.buildings,
        )? {
            self.refresh_preview_bounds(crate::construction_preview::category(&record)?)?;
            crate::ai_space::refresh_all(
                &mut self.world.city.category_footprints,
                &self.world.city.categories,
                image,
            )?;
        }
        Ok(())
    }

    pub(crate) fn refresh_preview_bounds(&mut self, category: usize) -> Result<(), String> {
        let chains = crate::building_pool::category_chains(
            &self.world.categories,
            &self.world.buildings,
            0x591318,
        )?;
        let mut height = 10_f32;
        for &slot in &chains[category] {
            let record = &self.world.buildings[slot];
            let value = if slot == crate::building_pool::COUNT {
                f32::from_le_bytes(record[0x168..0x16c].try_into().unwrap())
            } else {
                let handle = u32::from_le_bytes(record[0x170..0x174].try_into().unwrap());
                let model = handle
                    .checked_sub(1)
                    .and_then(|i| self.models.models.get(i as usize))
                    .ok_or("preview property model missing")?;
                f32::from_le_bytes(model.definition[88..92].try_into().unwrap())
            };
            height = height.max(value);
        }
        crate::building_pool::refresh_category_bounds(&mut self.world.categories[category], height);
        Ok(())
    }

    /// Read the authoritative city for the frontend's original construction
    /// form. The UI never supplies financial components or player identity.
    pub fn inspect_build(
        &mut self,
        request: &crate::build_panel::Request,
        assets: &CommandAssets<'_, '_>,
    ) -> Result<BuildInspection, String> {
        self.inspect_build_with_quote(request, assets, None)
    }

    fn inspect_build_with_quote(
        &mut self,
        request: &crate::build_panel::Request,
        assets: &CommandAssets<'_, '_>,
        displayed_quote: Option<f32>,
    ) -> Result<BuildInspection, String> {
        self.clear_build_preview(assets.image)?;
        let category = usize::try_from(request.category).map_err(|_| "negative build category")?;
        let row = self
            .world
            .categories
            .get(category)
            .ok_or("build category outside city")?;
        let rectangle = [
            request.origin[0],
            request.origin[1],
            request.origin[0]
                .wrapping_add(request.size[0])
                .wrapping_sub(1),
            request.origin[1]
                .wrapping_add(request.size[1])
                .wrapping_sub(1),
        ];
        let property_index = u32::from_le_bytes(row[0x8c..0x90].try_into().unwrap());
        let property = assets
            .image
            .item(crate::game_data::world::CATEGORY_CATALOG)?
            .rows
            .get(property_index as usize)
            .ok_or("Planning property outside the category catalogue")?;
        // Original4c35a8..4c35c0 applies the name-table district byte
        // after occupancy. Utilities and nonbuilding blocks cannot admit a lot.
        let placement_allowed =
            crate::building_pool::can_place(row[0x9c..0xcd].try_into().unwrap(), rectangle)
                && property.district != 0;
        let category_locked = row[0x6c] == 1;
        let player = self
            .roster
            .manager
            .players
            .iter()
            .position(|p| p.reference == self.roster.status.current_player)
            .ok_or("build current player missing")?;
        let owner = self.roster.manager.players[player].bytes[0x1bc].wrapping_add(1);
        if self.roster.manager.players[player].bytes[0x10] == 0 {
            return Err("Planning current player is inactive".into());
        }
        // This entry point is the UI inspection/submit bridge, not the low-level
        // command consumer. Revalidate the original planning gates against the
        // current worker state so a stale frontend snapshot cannot admit a lot.
        if let crate::build_panel::Entry::Message { text, .. } = crate::build_panel::entry(
            row[0x6d],
            row[5] == owner,
            u32::from_le_bytes(row[0x78..0x7c].try_into().unwrap()),
        ) {
            return Err(format!(
                "Planning permission changed (original message {text})"
            ));
        }
        let catalog = self
            .world
            .catalog
            .info
            .row(request.business as usize)
            .ok_or("Planning business outside catalog")?;
        let catalog_word = |at| u32::from_le_bytes(catalog[at..at + 4].try_into().unwrap());
        let type_allowed = if request.business == 43 {
            let identity = u32::from_le_bytes(row[0x8c..0x90].try_into().unwrap());
            let members = crate::build_panel::special_residential_group(assets.image, identity)?;
            let owners = self.world.categories.each_ref().map(|category| category[5]);
            request.kind == 1 && crate::build_panel::hotel_allowed(&members, row[5], &owners)?
        } else {
            catalog_word(0x0c) == request.kind
        };
        if catalog[0x30] == 0 || !type_allowed {
            return Err("Planning business is unavailable for this type".into());
        }
        let [width, depth] = request.size;
        let area = width
            .checked_mul(depth)
            .ok_or("Planning footprint area overflow")?;
        if width <= 0
            || depth <= 0
            || width >= 7
            || depth >= 7
            || area < catalog_word(0x38) as i32
            || area > catalog_word(0x3c) as i32
            || width.max(depth) > catalog_word(0x40) as i32
            || request.height < catalog_word(0x48) as i32
            || request.height > catalog_word(0x44) as i32
            || request.quality > 2
        {
            return Err("Planning dimensions outside original business limits".into());
        }
        let height =
            u8::try_from(request.height).map_err(|_| "build height outside original byte")?;
        let mut command = crate::construction::Command {
            category: category as i8,
            rectangle: rectangle.map(|v| v as i8),
            height: height as i8,
            kind: request.kind,
            business: request.business,
            variation: request.packed_model,
            quality: request.quality as i8,
            owner: owner as i8,
            components: [0.; 4],
        };
        let preview = if placement_allowed {
            let block = assets
                .board
                .blocks
                .iter()
                .find(|b| b.id == category)
                .ok_or("build block absent from board")?;
            crate::scene::SceneBuilding::resolve(
                crate::scene::BuildingSpec {
                    block: block.name.clone(),
                    lot: [
                        rectangle[0] as u8,
                        rectangle[1] as u8,
                        request.size[0] as u8,
                        request.size[1] as u8,
                    ],
                    height,
                    kind: request.kind as u8,
                    variation: request.packed_model,
                    quality: request.quality,
                    businesses: vec![],
                },
                assets.board,
                assets.file,
            )
            .ok()
        } else {
            None
        };
        let allowance = assets
            .image
            .item(crate::game_data::economy::CONSTRUCTION_ALLOWANCE)?
            .amount;
        let hour = self.world.clock.hour();
        let (total, affordable) = crate::construction::confirmation_quote(
            self.world.ledgers.players[player].cash,
            allowance,
            displayed_quote,
            || {
                crate::live_commands::quote(
                    &mut command,
                    &mut self.world.city,
                    &self.roster,
                    assets.image,
                    hour,
                )
                .map(|total| total as f32)
            },
        )?;
        Ok(BuildInspection {
            total,
            category_locked,
            placement_allowed,
            affordable,
            preview,
            submitted: false,
            command,
        })
    }

    /// Submission is queued on the worker; pausing does not secretly advance
    /// construction or skip the normal scheduler's command delay.
    pub fn submit_build(
        &mut self,
        request: &crate::build_panel::Request,
        assets: &CommandAssets<'_, '_>,
        event: impl FnMut(crate::live_commands::Event) -> Result<(), String>,
    ) -> Result<BuildInspection, String> {
        // Scripted producers do not retain a displayed planner quote.
        self.submit_build_with_quote(request, assets, None, event)
    }

    fn submit_build_with_quote(
        &mut self,
        request: &crate::build_panel::Request,
        assets: &CommandAssets<'_, '_>,
        displayed_quote: Option<f32>,
        event: impl FnMut(crate::live_commands::Event) -> Result<(), String>,
    ) -> Result<BuildInspection, String> {
        let mut result = self.inspect_build_with_quote(request, assets, displayed_quote)?;
        if result.allowed() {
            self.submit_command(
                crate::live_commands::Command::Build(result.command.clone()),
                assets,
                event,
            )?;
            result.submitted = true;
        }
        Ok(result)
    }
    /// Local450490 submission. Build commands must already contain the quote
    /// accepted by the original UI checks; its components survive the delay.
    pub fn submit_command(
        &mut self,
        command: crate::live_commands::Command,
        assets: &CommandAssets<'_, '_>,
        event: impl FnMut(crate::live_commands::Event) -> Result<(), String>,
    ) -> Result<(), String> {
        if let Some(connection) = &mut self.connected {
            // The authority's 0x451720 admits a construction (4517f2) before
            // scheduling it, exactly as a local game does; a rejected one is
            // dropped with sender success. A client leaves this to the authority.
            if let crate::live_commands::Command::Build(build) = &command
                && connection.commands.is_host()
            {
                let mut arena = crate::player_messages::Arena {
                    next: self.allocation_next,
                };
                let mut event = event;
                let admitted = crate::construction::admit(
                    build,
                    &mut self.world.city.categories,
                    &mut self.roster.manager.players,
                    &mut arena,
                    u32::from_le_bytes(self.roster.manager.bytes[12..16].try_into().unwrap()),
                    crate::player_messages::Routing {
                        current_player: self.roster.status.current_player,
                        network: [true, true],
                        prior: [0; 0x30],
                    },
                    |route, packet| {
                        event(crate::live_commands::Event::PlayerMessageRoute {
                            route,
                            packet: *packet,
                        })
                    },
                );
                self.allocation_next = arena.next;
                if !admitted? {
                    return Ok(());
                }
            }
            let targets = crate::network::commands::Targets::new(
                &self.world.city.buildings,
                &self.world.city.ledgers.businesses,
                &self.world.city.categories,
            );
            return connection.commands.submit(
                &connection.worker,
                command,
                &mut self.live_commands,
                &mut self.world.city.categories,
                targets,
                self.world.clock.timing[0],
            );
        }
        self.command_batch(Some(command), assets, event)
    }

    /// Bind this at original scheduler helper480ec0, before pending-world work.
    pub fn drain_commands(
        &mut self,
        assets: &CommandAssets<'_, '_>,
        event: impl FnMut(crate::live_commands::Event) -> Result<(), String>,
    ) -> Result<(), String> {
        let result = self.command_batch(None, assets, event);
        // The original keeps one player record that commands update directly;
        // copy the accounts into it, as after a tick batch.
        result.and_then(|()| self.roster.publish_accounts(&self.world.city))
    }

    ///48b350/48b480 callbacks use the retained current-player scratch packet.
    /// The local host chooses zero for original unwritten stack-prior bytes.
    pub fn respond_human_dialog(
        &mut self,
        callback_address: u32,
        button: u32,
        message_kind: u32,
        network: [bool; 2],
        mut event: impl FnMut(crate::live_commands::Event) -> Result<(), String>,
    ) -> Result<(), String> {
        use crate::{human_reply, live_commands, player_messages};
        // In a connected game a client's reply leaves for the authority, and
        // the authority's reply to a remote human goes to that human's peer.
        let carried = self.connected.is_some();
        let mut outbox = Vec::new();
        let mut acceptances = Vec::new();
        let mut event = |call: live_commands::Event| match call {
            live_commands::Event::PlayerMessageRoute {
                route:
                    route @ (player_messages::Route::NetworkSend
                    | player_messages::Route::NetworkRecipient { .. }),
                packet,
            } if carried => {
                outbox.push((route, packet));
                Ok(())
            }
            live_commands::Event::PlayerMessageRoute {
                route: player_messages::Route::NetworkRecipient { slot },
                packet,
            } if !carried => {
                drop_offline_network_recipient(slot, &packet);
                Ok(())
            }
            other => event(other),
        };
        let current = self.roster.status.current_player;
        let slot = self
            .roster
            .manager
            .players
            .iter()
            .position(|p| p.reference == current)
            .ok_or("human dialog current player unresolved")?;
        if callback_address == 0x48b480 {
            return human_reply::dismiss_notice(&mut self.roster.manager.players[slot]);
        }
        if callback_address != 0x48b350 {
            return Err(format!(
                "human dialog callback{callback_address:08x} unresolved"
            ));
        }
        let references: Vec<_> = self
            .roster
            .manager
            .players
            .iter()
            .map(|p| p.reference)
            .collect();
        let (before, tail) = self.roster.manager.players.split_at_mut(slot);
        let (player, after) = tail.split_first_mut().unwrap();
        let mut arena = player_messages::Arena {
            next: self.allocation_next,
        };
        let visible = u8::from(self.world.auction.presentation.visible);
        let result = human_reply::offer_response(
            player,
            &mut human_reply::World {
                categories: &mut self.world.city.categories,
                player_references: &references,
            },
            &human_reply::Inputs {
                button,
                message_kind,
                command_prior: [0; 52],
            },
            |call, player, world| {
                match call {
                    // A connected peer's acceptance is scheduled by the
                    // authority for every peer (0x450490 -> 0x451720).
                    human_reply::Call::Auction { descriptor } if carried => {
                        acceptances.push(descriptor);
                    }
                    human_reply::Call::Auction { descriptor } => {
                        if network[0] && !network[1] {
                            return Err("human accepted offer requires network transport".into());
                        }
                        self.live_commands.submit_with_delay(live_commands::Command::Auction{descriptor},self.world.clock.timing[0],descriptor[16]!=0,0,|_|Err("human auction delay wrapped into synchronous execution".into()))?;
                    }
                    human_reply::Call::Refuse { packet, .. } => {
                        player_messages::reply_with_players(
                            &packet,
                            0x26,
                            [0x5f5e0ff; 4],
                            &mut player_messages::SplitPlayers {
                                before,
                                current: player,
                                after,
                            },
                            &mut arena,
                            player_messages::Routing {
                                current_player: current,
                                network,
                                prior: [0; 48],
                            },
                            |route, packet, _| {
                                if let player_messages::Route::PropertyRefresh { category } = route
                                {
                                    crate::category_ownership::property_view(
                                        world
                                            .categories
                                            .get_mut(category as usize)
                                            .ok_or("human refusal category outside pool")?,
                                        visible,
                                        1,
                                    );
                                }
                                event(live_commands::Event::PlayerMessageRoute {
                                    route,
                                    packet: *packet,
                                })
                            },
                        )?;
                    }
                }
                Ok(())
            },
        );
        self.allocation_next = arena.next;
        result?;
        if let Some(connection) = &mut self.connected {
            let acceptor = u8::try_from(slot).map_err(|_| "human dialog row outside roster")?;
            for descriptor in acceptances {
                connection.commands.submit_offer_acceptance(
                    &connection.worker,
                    descriptor,
                    acceptor,
                    &mut self.live_commands,
                    &mut self.world.city.categories,
                    self.world.clock.timing[0],
                )?;
            }
            for (route, packet) in outbox {
                connection
                    .commands
                    .send_player_message(&connection.worker, route, &packet)?;
            }
        }
        Ok(())
    }
    /// Immediate local464610 action consumer, used by the original auction UI
    /// producers. Admission and control availability belong to the caller.
    pub fn apply_auction_action(
        &mut self,
        command: crate::ai_messages::offers::auction::Command,
        assets: &CommandAssets<'_, '_>,
        mut event: impl FnMut(crate::live_commands::Event) -> Result<u32, String>,
    ) -> Result<(), String> {
        let mut descriptor = [0; 52];
        descriptor[4..8].copy_from_slice(&0x1fu32.to_le_bytes());
        for (off, value) in [
            (20, command.action),
            (24, command.participant),
            (28, command.amount),
        ] {
            descriptor[off..off + 4].copy_from_slice(&value.to_le_bytes());
        }
        if let Some(connection) = &mut self.connected {
            if connection.synchronization.barrier.active {
                return Ok(());
            }
            return connection.commands.submit_auction(
                &connection.worker,
                descriptor,
                0,
                &mut self.live_commands,
                &mut self.world.city.categories,
                self.world.clock.timing[0],
            );
        }
        let mut event = |call: crate::live_commands::Event| match call {
            crate::live_commands::Event::PlayerMessageRoute {
                route: crate::player_messages::Route::NetworkRecipient { slot },
                packet,
            } => {
                drop_offline_network_recipient(slot, &packet);
                Ok(0)
            }
            other => event(other),
        };
        if self.tutorial_state != 1 {
            let mut messages = crate::player_messages::Context {
                arena: crate::player_messages::Arena {
                    next: self.allocation_next,
                },
                current_player: self.roster.status.current_player,
                network: [false, false],
                prior: [0; 48],
            };
            let mut runtime = crate::live_commands::Runtime {
                city: &mut self.world.city,
                roster: &mut self.roster,
                population: &mut self.population,
                utilities: &mut self.hooks.utilities,
                board: assets.board,
                event_cards: &mut self.event_cards,
                message_context: &mut messages,
            };
            let result = runtime.auction_phase(
                &descriptor,
                &mut self.world.clock,
                [false, false],
                |call, _| event(call),
            );
            self.allocation_next = messages.arena.next;
            return result;
        }
        let procedural = std::cell::RefCell::new(crate::map_script::procedural::Context {
            random: &mut self.procedural_random_state,
            selected: &mut self.building_selection,
        });
        let script_random = std::cell::RefCell::new(&mut self.script_random_state);
        let mut context = self.world.script_context(
            assets.image,
            &self.resident_models,
            level_startup::HostContext {
                precision: crate::x87::Precision::Pc64,
                accounting_enabled: true,
                difficulty: self.difficulty as i32,
                notifications: self.world.city.ai_demand.ready != 0,
                auxiliary_template: self.policy.auxiliary_prior_bytes,
                category_base: 0x617628,
                building_base: 0x591318,
            },
        )?;
        context.script_random = Some(&script_random);
        context.procedural = Some(&procedural);
        let mut geometry = crate::building_geometry::BuildingGeometry::new(
            assets.board,
            assets.file,
            std::mem::take(&mut self.models),
        );
        let mut utilities =
            std::mem::replace(&mut self.hooks.utilities, economy::Utilities::new([0; 4]));
        let mut messages = crate::player_messages::Context {
            arena: crate::player_messages::Arena {
                next: self.allocation_next,
            },
            current_player: self.roster.status.current_player,
            network: [false, false],
            prior: [0; 48],
        };
        let hooks = std::cell::RefCell::new(&mut self.hooks);
        let mut announcement = tutorial_announcement::Bridge {
            scripts: &mut self.scripts,
            hooks: &hooks,
            context: &mut context,
        };
        let mut runtime = crate::live_commands::Runtime {
            city: &mut self.world.city,
            roster: &mut self.roster,
            population: &mut self.population,
            utilities: &mut utilities,
            board: assets.board,
            event_cards: &mut self.event_cards,
            message_context: &mut messages,
        };
        let result = runtime.auction_phase_with_tutorial(
            &descriptor,
            &mut self.world.clock,
            [false, false],
            Some((self.tutorial_state, &mut geometry, &mut announcement)),
            |call, _| event(call),
        );
        self.hooks.utilities = utilities;
        self.models = std::mem::take(geometry.registrar_mut());
        self.allocation_next = messages.arena.next;
        result
    }
    fn command_batch(
        &mut self,
        command: Option<crate::live_commands::Command>,
        assets: &CommandAssets<'_, '_>,
        mut event: impl FnMut(crate::live_commands::Event) -> Result<(), String>,
    ) -> Result<(), String> {
        use crate::{building_geometry::BuildingGeometry, live_commands};
        let offline = self.connected.is_none();
        let mut event = |call: live_commands::Event| match call {
            live_commands::Event::PlayerMessageRoute {
                route: crate::player_messages::Route::NetworkRecipient { slot },
                packet,
            } if offline => {
                drop_offline_network_recipient(slot, &packet);
                Ok(())
            }
            other => event(other),
        };
        let procedural = std::cell::RefCell::new(crate::map_script::procedural::Context {
            random: &mut self.procedural_random_state,
            selected: &mut self.building_selection,
        });
        let script_random = std::cell::RefCell::new(&mut self.script_random_state);
        let mut script_context = if self.tutorial_state == 1 {
            Some(self.world.script_context(
                assets.image,
                &self.resident_models,
                level_startup::HostContext {
                    precision: crate::x87::Precision::Pc64,
                    accounting_enabled: true,
                    difficulty: self.difficulty as i32,
                    notifications: self.world.city.ai_demand.ready != 0,
                    auxiliary_template: self.policy.auxiliary_prior_bytes,
                    category_base: 0x617628,
                    building_base: 0x591318,
                },
            )?)
        } else {
            None
        };
        if let Some(context) = &mut script_context {
            context.script_random = Some(&script_random);
            context.procedural = Some(&procedural);
        }
        let mut geometry =
            BuildingGeometry::new(assets.board, assets.file, std::mem::take(&mut self.models));
        // Direct command submission uses deterministic zero prior packet bytes;
        // scheduler-driven submission uses its explicit Session policy instead.
        let mut command_messages = crate::player_messages::Context {
            arena: crate::player_messages::Arena {
                next: self.allocation_next,
            },
            current_player: self.roster.status.current_player,
            network: [false, false],
            prior: [0; 0x30],
        };
        let mut utilities =
            std::mem::replace(&mut self.hooks.utilities, economy::Utilities::new([0; 4]));
        let result = (|| {
            let mut context = live_commands::CommandContext {
                image: assets.image,
                clock: &mut self.world.clock,
                accounting_enabled: true,
                notifications: self.world.city.ai_demand.ready != 0,
                tutorial_state: self.tutorial_state,
                network_enabled: false,
                network_override: false,
                utility_factor: self.world.city.settings.selected_income().multiplier,
            };
            let mut runtime = live_commands::Runtime {
                event_cards: &mut self.event_cards,
                message_context: &mut command_messages,
                city: &mut self.world.city,
                roster: &mut self.roster,
                population: &mut self.population,
                utilities: &mut utilities,
                board: assets.board,
            };
            let hooks = std::cell::RefCell::new(&mut self.hooks);
            let mut announcement =
                script_context
                    .as_mut()
                    .map(|context| tutorial_announcement::Bridge {
                        scripts: &mut self.scripts,
                        hooks: &hooks,
                        context,
                    });
            let submission_tick = context.clock.timing[0];
            let mut drain_clocks = context.clock.timing[..2].try_into().unwrap();
            if let Some(live_commands::Command::Build(command)) = &command {
                let admitted = crate::construction::admit(
                    command,
                    &mut runtime.city.categories,
                    &mut runtime.roster.manager.players,
                    &mut runtime.message_context.arena,
                    u32::from_le_bytes(runtime.roster.manager.bytes[12..16].try_into().unwrap()),
                    crate::player_messages::Routing {
                        current_player: runtime.message_context.current_player,
                        network: runtime.message_context.network,
                        prior: runtime.message_context.prior,
                    },
                    |route, packet| {
                        event(live_commands::Event::PlayerMessageRoute {
                            route,
                            packet: *packet,
                        })
                    },
                )?;
                if !admitted {
                    return Ok(());
                }
            }
            let apply = |command: &live_commands::Command| {
                runtime.apply_with_announcement(
                    command,
                    &mut context,
                    &mut geometry,
                    announcement
                        .as_mut()
                        .map(|bridge| bridge as &mut dyn live_commands::TutorialAnnouncement),
                    |call, _clock| event(call),
                )
            };
            if let Some(command) = command {
                self.live_commands
                    .submit(command, submission_tick, true, apply)
            } else {
                drop(apply);
                self.live_commands
                    .drain_scheduling(&mut drain_clocks, |command, enqueue| {
                        runtime.apply_with_announcement(
                            command,
                            &mut context,
                            &mut geometry,
                            announcement.as_mut().map(|bridge| {
                                bridge as &mut dyn live_commands::TutorialAnnouncement
                            }),
                            |call, _clock| {
                                if let live_commands::Event::AuctionQueue {
                                    descriptor,
                                    additional_delay,
                                } = call
                                {
                                    enqueue(
                                        live_commands::Command::Auction { descriptor },
                                        crate::local_commands::Schedule::Local {
                                            delayed: descriptor[16] != 0,
                                            additional: additional_delay,
                                        },
                                    )
                                } else if let live_commands::Event::CategoryReadyAt {
                                    category,
                                    normal_tick,
                                } = call
                                {
                                    enqueue(
                                        live_commands::Command::CategoryReady { category },
                                        crate::local_commands::Schedule::Normal {
                                            due: normal_tick,
                                        },
                                    )
                                } else if let live_commands::Event::Outcome(
                                    crate::outcome_notice::Call::Timers(timers),
                                ) = call
                                {
                                    timers.apply(&mut hooks.borrow_mut().timers);
                                    Ok(())
                                } else if matches!(
                                    call,
                                    live_commands::Event::Elimination(
                                        crate::player_elimination::Call::FinishLocal
                                    )
                                ) {
                                    crate::player_elimination::finish_local(
                                        self.network_command_timer,
                                        &mut hooks.borrow_mut().timers,
                                    )?;
                                    event(call)
                                } else {
                                    event(call)
                                }
                            },
                        )
                    })
            }
        })();
        self.hooks.utilities = utilities;
        self.models = std::mem::take(geometry.registrar_mut());
        self.allocation_next = command_messages.arena.next;
        result
    }

    /// Complete construction/demolition transition pass. The host owns effect
    /// allocation and resource release; shared code owns list/occupancy stores.
    pub fn advance_pending(
        &mut self,
        image: &crate::pe::PeImage<'_>,
        board: &crate::board::Board,
        controls: &mut crate::pending_world::Controls,
        mut effect: impl FnMut(
            crate::live_commands::PendingCall,
            Option<&mut [u8; 0x394]>,
        ) -> Result<u32, String>,
    ) -> Result<(), String> {
        struct Heights<'a>(&'a [crate::building_models::Model]);
        impl crate::building_pool::GeometryBinding for Heights<'_> {
            fn prepare(&mut self, _: usize, _: &mut [u8; 0x394]) -> Result<(), String> {
                Err("pending transitions cannot create geometry".into())
            }
            fn model_height(&mut self, handle: u32) -> Result<f32, String> {
                let model = self
                    .0
                    .get(handle.wrapping_sub(1) as usize)
                    .ok_or("pending model handle unresolved")?;
                Ok(f32::from_le_bytes(
                    model.definition[88..92].try_into().unwrap(),
                ))
            }
            fn demolition_height(&mut self, handle: u32) -> Result<f32, String> {
                self.0
                    .get(handle.wrapping_sub(1) as usize)
                    .map(|model| model.demolition_height)
                    .ok_or_else(|| "pending model handle unresolved".into())
            }
        }
        let tree_state = self.models.tree_state.clone();
        let result = crate::live_commands::PendingRuntime {
            image,
            city: &mut self.world.city,
            roster: &self.roster,
            commands: &mut self.live_commands,
            selected: &mut self.building_selection,
        }
        .advance(
            self.world.clock.timing[0],
            controls,
            &mut Heights(&self.models.models),
            |call, mut record| {
                if matches!(
                    call,
                    crate::live_commands::PendingCall::ReleaseBuilding { .. }
                ) {
                    crate::building_models::release_record_with_trees(
                        record
                            .as_deref_mut()
                            .ok_or("missing building release record")?,
                        tree_state.as_ref(),
                    )?;
                }
                let value = effect(call, record)?;
                if let crate::live_commands::PendingCall::ReleaseBuilding { building, .. } = call {
                    self.models.bindings.remove(&building);
                }
                Ok(value)
            },
        );
        let refreshed = self.population.refresh_city(&self.world.city, board);
        result.and(refreshed)
    }

    #[cfg(feature = "graphics")]
    pub fn scene(
        &self,
        build_file: &[u8],
        original: crate::render_scene::OriginalAssets<'_>,
        suncols: &[u8],
        camera: Option<crate::flyby::CameraSample>,
        animated: bool,
    ) -> Result<crate::render_scene::Scene, String> {
        self.scene_with_style(build_file, original, suncols, camera, animated, None)
    }

    // Preserve the established scene() fixture inputs while adding one shared
    //host palette; combining those inputs would churn independent callers.
    #[allow(clippy::too_many_arguments)]
    #[cfg(feature = "graphics")]
    pub fn scene_with_style(
        &self,
        build_file: &[u8],
        original: crate::render_scene::OriginalAssets<'_>,
        suncols: &[u8],
        camera: Option<crate::flyby::CameraSample>,
        animated: bool,
        style: Option<&crate::board_style::Style>,
    ) -> Result<crate::render_scene::Scene, String> {
        self.scene_with_style_data(build_file, original, suncols, camera, animated, style, None)
    }

    /// `scene_with_style` reusing the host's retained game-data store for the
    /// assembler's PE images (same output, see `assemble_with_style_data`).
    #[allow(clippy::too_many_arguments)]
    #[cfg(feature = "graphics")]
    pub fn scene_with_style_data(
        &self,
        build_file: &[u8],
        original: crate::render_scene::OriginalAssets<'_>,
        suncols: &[u8],
        camera: Option<crate::flyby::CameraSample>,
        animated: bool,
        style: Option<&crate::board_style::Style>,
        game_data: Option<&crate::game_data::GameDataStore>,
    ) -> Result<crate::render_scene::Scene, String> {
        self.scene_with_style_cached(
            build_file, original, suncols, camera, animated, style, game_data, None,
        )
    }

    /// `scene_with_style_data` reusing static assembly caches across city
    /// rebuilds (setup/board, `FontPanels` atlas, sky/star tables, static halo
    /// assets, and scenery meshes). Output is bit-identical to
    /// `scene_with_style_data`.
    #[allow(clippy::too_many_arguments)]
    #[cfg(feature = "graphics")]
    pub fn scene_with_style_cached(
        &self,
        build_file: &[u8],
        original: crate::render_scene::OriginalAssets<'_>,
        suncols: &[u8],
        camera: Option<crate::flyby::CameraSample>,
        animated: bool,
        style: Option<&crate::board_style::Style>,
        game_data: Option<&crate::game_data::GameDataStore>,
        static_cache: Option<&mut crate::render_scene::StaticAssemblyCache>,
    ) -> Result<crate::render_scene::Scene, String> {
        let request = crate::render_scene::Request {
            build_file,
            source: crate::render_scene::Source::RuntimeBuildings {
                records: &self.world.buildings,
                category_base: crate::building_geometry::V14_CATEGORY_BASE,
            },
            original: Some(original),
            suncols: Some(suncols),
            phase: Some(self.world.clock.hour()),
            camera,
            width: 1280,
            height: 960,
            animated,
        };
        let mut scene = crate::render_scene::assemble_with_static_cache(
            request,
            style,
            game_data,
            static_cache,
        )?;
        scene.set_street_furniture_era(self.world.clock.calendar[2])?;
        self.refresh_scene_records(&mut scene)?;
        if let Some(image) = self.window_texture.current() {
            scene.set_window_pixels(image.pixels)?;
        }
        Ok(scene)
    }

    /// The business a building links to (building+0x1c), checked against its
    /// pool record, owner, catalog row and discriminator. `building_kind` is
    /// the building's kind word (building+0x24).
    ///
    /// The window runs this for every building when it refreshes the scene's
    /// records ([`Self::refresh_scene_records`]); `game headless --save` runs
    /// it through [`Self::validate_business_links`] after loading. Both
    /// therefore refuse the same cities.
    pub fn linked_business(
        &self,
        building_slot: usize,
        building_kind: u8,
    ) -> Result<Option<LinkedBusiness<'_>>, String> {
        let record = &self.world.buildings[building_slot];
        let business_slot = i32::from_le_bytes(record[0x1c..0x20].try_into().unwrap());
        if business_slot == -1 {
            return Ok(None);
        }
        let business_slot =
            usize::try_from(business_slot).map_err(|_| "negative initialized business slot")?;
        let business = self
            .world
            .ledgers
            .businesses
            .get(business_slot)
            .ok_or("initialized business leaves pool")?;
        if business[0x21c] == 0
            || usize::from(u16::from_le_bytes(business[8..10].try_into().unwrap())) != building_slot
        {
            return Err("initialized business/building linkage disagrees".into());
        }
        // 40c5ae/418ff3 color the adjustment title from business+0xa,
        // which may differ from the building+0x2d land proprietor.
        let owner_character = if business[0xa] == 0 {
            None
        } else {
            let player = self
                .roster
                .manager
                .players
                .get(usize::from(business[0xa]) - 1)
                .ok_or("initialized business owner leaves roster")?;
            let character = u32::from_le_bytes(player.bytes[0x150..0x154].try_into().unwrap());
            if character >= 10 {
                return Err("initialized business owner character leaves palette".into());
            }
            Some(character)
        };
        let kind = u32::from_le_bytes(business[4..8].try_into().unwrap());
        if business[..4] == [1, 0, 0, 0] {
            let info = self
                .world
                .catalog
                .info
                .row(kind as usize)
                .ok_or("initialized apartment leaves catalog")?;
            if building_kind != 1 || info[0xc..0x10] != [1, 0, 0, 0] {
                return Err("initialized apartment discriminator disagrees".into());
            }
            Ok(Some(LinkedBusiness::Apartment {
                business_slot,
                name_text_id: u32::from_le_bytes(info[4..8].try_into().unwrap()),
                record: business,
                owner_character,
            }))
        } else if business[..4] == [0; 4] || business[..4] == [2, 0, 0, 0] {
            let info = self
                .world
                .catalog
                .info
                .row(kind as usize)
                .ok_or("initialized business leaves catalog")?;
            if !initialized_business_agrees(building_kind, kind, business, info) {
                return Err("initialized business discriminator disagrees".into());
            }
            Ok(Some(LinkedBusiness::Business {
                business_slot,
                business_type: kind,
                name_text_id: u32::from_le_bytes(info[4..8].try_into().unwrap()),
                record: business,
                owner_character,
            }))
        } else {
            Ok(None)
        }
    }

    /// Check every live building's business link the way the window does when
    /// it prepares a loaded city, without building a scene.
    pub fn validate_business_links(&self) -> Result<(), String> {
        for (slot, record) in self.world.buildings.iter().enumerate() {
            if record[0x3f] != 0 {
                self.linked_business(slot, record[0x24])?;
            }
        }
        Ok(())
    }

    /// Refresh current business/player metadata without rebuilding unchanged meshes.
    #[cfg(feature = "graphics")]
    pub fn refresh_scene_records(
        &self,
        scene: &mut crate::render_scene::Scene,
    ) -> Result<(), String> {
        scene.saved_business_catalog = Some(self.world.catalog.info.clone());
        scene.saved_commodity_rows = Some(self.world.commodities.rows);
        // 0x4138b0 consumes 0x445f50's category append order, not pool order.
        let chains = crate::building_pool::category_chains(
            &self.world.categories,
            &self.world.buildings,
            0x591318,
        )?;
        for building in &mut scene.inspection_buildings {
            let slot = building
                .runtime_slot
                .ok_or("initialized building identity missing")?;
            building.category_position = chains[building.category]
                .iter()
                .position(|&linked| linked == slot)
                .ok_or("initialized building absent from category chain")?;
            building.initialized_apartment = None;
            building.initialized_business = None;
            building.saved_owner_character = None;
            let record = &self.world.buildings[slot];
            if record[0x2d] != 0 {
                let player = self
                    .roster
                    .manager
                    .players
                    .get(usize::from(record[0x2d]) - 1)
                    .ok_or("live building owner leaves roster")?;
                let character = u32::from_le_bytes(player.bytes[0x150..0x154].try_into().unwrap());
                if character >= 10 {
                    return Err("live building owner character leaves palette".into());
                }
                building.saved_owner_character = Some(character);
            }
            match self.linked_business(slot, building.kind)? {
                None => {}
                Some(LinkedBusiness::Apartment {
                    business_slot,
                    name_text_id,
                    record,
                    owner_character,
                }) => {
                    building.initialized_apartment =
                        Some(crate::render_scene::InitializedApartmentInspection {
                            slot: business_slot,
                            name_text_id,
                            record: *record,
                            owner_character,
                        });
                }
                Some(LinkedBusiness::Business {
                    business_slot,
                    business_type,
                    name_text_id,
                    record,
                    owner_character,
                }) => {
                    building.initialized_business =
                        Some(crate::render_scene::SavedBusinessInspection {
                            slot: business_slot,
                            record: *record,
                            owner_character,
                            business_type,
                            name_text_id,
                            account: crate::economy::BusinessAccount::from_saved(
                                &crate::save::SavedBusiness { bytes: record },
                            ),
                        });
                }
            }
        }
        Ok(())
    }

    pub fn initialize(input: Inputs<'_, 'data>, policy: Policy) -> Result<Self, String> {
        Self::initialize_with_catalog(input, policy, CatalogLaunchOptions::default())
    }

    /// Start from the host's loaded campaign profile, preserving its unlocks
    /// and selected level before the level scripts run.
    pub fn initialize_campaign(
        input: Inputs<'_, 'data>,
        policy: Policy,
        catalog: crate::level_catalog::Catalog,
        profile_path: std::path::PathBuf,
    ) -> Result<Self, String> {
        Self::initialize_with_catalog(
            input,
            policy,
            CatalogLaunchOptions {
                supplied_catalog: Some(catalog),
                profile_path: Some(profile_path),
                ..Default::default()
            },
        )
    }

    pub fn initialize_campaign_with_style(
        input: Inputs<'_, 'data>,
        policy: Policy,
        catalog: crate::level_catalog::Catalog,
        profile_path: std::path::PathBuf,
        style: &crate::board_style::Style,
    ) -> Result<Self, String> {
        Self::initialize_with_catalog(
            input,
            policy,
            CatalogLaunchOptions {
                supplied_catalog: Some(catalog),
                profile_path: Some(profile_path),
                style: Some(style),
                ..Default::default()
            },
        )
    }

    /// Start with the host-selected compatibility policy. Legacy entry points
    /// above deliberately retain the original v1.4 ownership result.
    pub fn initialize_campaign_compatible(
        input: Inputs<'_, 'data>,
        policy: Policy,
        catalog: crate::level_catalog::Catalog,
        profile_path: std::path::PathBuf,
        compatibility: crate::compatibility::Mode,
    ) -> Result<Self, String> {
        Self::initialize_with_catalog(
            input,
            policy,
            CatalogLaunchOptions {
                supplied_catalog: Some(catalog),
                profile_path: Some(profile_path),
                compatibility,
                ..Default::default()
            },
        )
    }

    pub fn initialize_campaign_with_style_and_compatibility(
        input: Inputs<'_, 'data>,
        policy: Policy,
        catalog: crate::level_catalog::Catalog,
        profile_path: std::path::PathBuf,
        style: &crate::board_style::Style,
        compatibility: crate::compatibility::Mode,
    ) -> Result<Self, String> {
        Self::initialize_with_catalog(
            input,
            policy,
            CatalogLaunchOptions {
                supplied_catalog: Some(catalog),
                profile_path: Some(profile_path),
                style: Some(style),
                compatibility,
                ..Default::default()
            },
        )
    }

    /// Fresh offline kernel only. Policy.seed is injected by the host; offline
    /// wall-clock sampling belongs at the future launch boundary. The selected
    /// profile destination is independent of editable participant names; None
    /// is reserved for callers without a named profile. Original 0x4ba3af
    /// persists offline Skirmish through the same writer as campaign results.
    pub fn initialize_skirmish(
        input: Inputs<'_, 'data>,
        policy: Policy,
        catalog: crate::level_catalog::Catalog,
        launch: SkirmishLaunch,
        profile_path: Option<std::path::PathBuf>,
    ) -> Result<Self, String> {
        Self::initialize_skirmish_inner(input, policy, catalog, launch, profile_path, None, None)
    }

    pub fn initialize_skirmish_with_style(
        input: Inputs<'_, 'data>,
        policy: Policy,
        catalog: crate::level_catalog::Catalog,
        launch: SkirmishLaunch,
        profile_path: Option<std::path::PathBuf>,
        style: &crate::board_style::Style,
    ) -> Result<Self, String> {
        Self::initialize_skirmish_inner(
            input,
            policy,
            catalog,
            launch,
            profile_path,
            Some(style),
            None,
        )
    }

    fn initialize_skirmish_inner(
        mut input: Inputs<'_, 'data>,
        policy: Policy,
        catalog: crate::level_catalog::Catalog,
        launch: SkirmishLaunch,
        profile_path: Option<std::path::PathBuf>,
        style: Option<&crate::board_style::Style>,
        process: Option<crate::process_runtime::Handle>,
    ) -> Result<Self, String> {
        launch.validate()?;
        let options = crate::skirmish::Options::from_pe(input.image)?;
        let rule = options
            .rules()
            .iter()
            .find(|r| r.kind == launch.objective_kind)
            .ok_or("unknown Skirmish objective")?;
        if launch.target < rule.minimum as f32
            || launch.target > rule.maximum as f32
            || launch.target.fract() != 0.
        {
            return Err("Skirmish target outside original bounds".into());
        }
        input.difficulty = launch.difficulty;
        Self::initialize_with_catalog(
            input,
            policy,
            CatalogLaunchOptions {
                supplied_catalog: Some(catalog),
                profile_path,
                style,
                skirmish: Some(launch),
                process,
                ..Default::default()
            },
        )
    }

    /// Authored startup without a named profile, for read-only/import callers.
    pub fn initialize_custom_with_style(
        input: Inputs<'_, 'data>,
        policy: Policy,
        catalog: crate::level_catalog::Catalog,
        style: &crate::board_style::Style,
        compatibility: crate::compatibility::Mode,
    ) -> Result<Self, String> {
        Self::initialize_custom_with_style_and_profile(
            input,
            policy,
            catalog,
            None,
            style,
            compatibility,
        )
    }

    /// Original Custom completion uses the active named profile and shared
    /// catalog. The caller supplies its progress destination independently of saves.
    pub fn initialize_custom_with_style_and_profile(
        input: Inputs<'_, 'data>,
        policy: Policy,
        catalog: crate::level_catalog::Catalog,
        profile_path: Option<std::path::PathBuf>,
        style: &crate::board_style::Style,
        compatibility: crate::compatibility::Mode,
    ) -> Result<Self, String> {
        let level = catalog
            .levels
            .iter()
            .find(|level| custom::same_directory(level.directory(), input.scenario.as_bytes()))
            .ok_or("custom scenario missing from registered catalog")?;
        if !custom::valid_level(level) {
            return Err("invalid custom scenario identity".into());
        }
        Self::initialize_with_catalog(
            input,
            policy,
            CatalogLaunchOptions {
                supplied_catalog: Some(catalog),
                profile_path,
                style: Some(style),
                compatibility,
                ..Default::default()
            },
        )
    }

    /// Explicit process identity for standalone callers that execute Game.performance.
    pub fn initialize_in_process(
        input: Inputs<'_, 'data>,
        policy: Policy,
        process: crate::process_runtime::Handle,
    ) -> Result<Self, String> {
        Self::initialize_with_catalog(
            input,
            policy,
            CatalogLaunchOptions {
                process: Some(process),
                ..Default::default()
            },
        )
    }
    pub fn initialize_campaign_with_style_and_compatibility_in_process(
        input: Inputs<'_, 'data>,
        policy: Policy,
        catalog: crate::level_catalog::Catalog,
        profile_path: std::path::PathBuf,
        style: &crate::board_style::Style,
        compatibility: crate::compatibility::Mode,
        process: Option<crate::process_runtime::Handle>,
    ) -> Result<Self, String> {
        Self::initialize_with_catalog(
            input,
            policy,
            CatalogLaunchOptions {
                supplied_catalog: Some(catalog),
                profile_path: Some(profile_path),
                style: Some(style),
                compatibility,
                process,
                ..Default::default()
            },
        )
    }
    pub fn initialize_skirmish_with_style_in_process(
        input: Inputs<'_, 'data>,
        policy: Policy,
        catalog: crate::level_catalog::Catalog,
        launch: SkirmishLaunch,
        profile_path: Option<std::path::PathBuf>,
        style: &crate::board_style::Style,
        process: Option<crate::process_runtime::Handle>,
    ) -> Result<Self, String> {
        Self::initialize_skirmish_inner(
            input,
            policy,
            catalog,
            launch,
            profile_path,
            Some(style),
            process,
        )
    }
    pub fn initialize_custom_with_style_and_profile_in_process(
        input: Inputs<'_, 'data>,
        policy: Policy,
        catalog: crate::level_catalog::Catalog,
        profile_path: Option<std::path::PathBuf>,
        style: &crate::board_style::Style,
        compatibility: crate::compatibility::Mode,
        process: Option<crate::process_runtime::Handle>,
    ) -> Result<Self, String> {
        let level = catalog
            .levels
            .iter()
            .find(|level| custom::same_directory(level.directory(), input.scenario.as_bytes()))
            .ok_or("custom scenario missing from registered catalog")?;
        if !custom::valid_level(level) {
            return Err("invalid custom scenario identity".into());
        }
        Self::initialize_with_catalog(
            input,
            policy,
            CatalogLaunchOptions {
                supplied_catalog: Some(catalog),
                profile_path,
                style: Some(style),
                compatibility,
                process,
                ..Default::default()
            },
        )
    }

    fn initialize_with_catalog(
        input: Inputs<'_, 'data>,
        policy: Policy,
        options: CatalogLaunchOptions<'_>,
    ) -> Result<Self, String> {
        Self::initialize_joined(
            input,
            policy,
            options.supplied_catalog,
            options.profile_path,
            false,
            options.style,
            options.compatibility,
            options.skirmish,
            options.process,
            None,
        )
    }

    // Public session startup entry point mirroring initialize_joined_inner for frontend/headless callers.
    #[allow(clippy::too_many_arguments)]
    pub fn initialize_joined(
        input: Inputs<'_, 'data>,
        policy: Policy,
        supplied_catalog: Option<crate::level_catalog::Catalog>,
        profile_path: Option<std::path::PathBuf>,
        load_mode: bool,
        style: Option<&crate::board_style::Style>,
        compatibility: crate::compatibility::Mode,
        skirmish: Option<SkirmishLaunch>,
        process: Option<crate::process_runtime::Handle>,
        dispatch: Option<crate::process_dispatch::Seed>,
    ) -> Result<Self, String> {
        Self::initialize_joined_with_custom_maps(
            input,
            policy,
            supplied_catalog,
            profile_path,
            load_mode,
            style,
            compatibility,
            skirmish,
            process,
            dispatch,
            None,
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub fn initialize_joined_with_custom_maps(
        input: Inputs<'_, 'data>,
        policy: Policy,
        supplied_catalog: Option<crate::level_catalog::Catalog>,
        profile_path: Option<std::path::PathBuf>,
        load_mode: bool,
        style: Option<&crate::board_style::Style>,
        compatibility: crate::compatibility::Mode,
        skirmish: Option<SkirmishLaunch>,
        process: Option<crate::process_runtime::Handle>,
        dispatch: Option<crate::process_dispatch::Seed>,
        custom_maps_dir: Option<&Path>,
    ) -> Result<Self, String> {
        Self::initialize_joined_inner(
            input,
            policy,
            supplied_catalog,
            profile_path,
            load_mode,
            style,
            compatibility,
            skirmish,
            process,
            dispatch,
            None,
            None,
            custom_maps_dir,
        )
    }
    pub fn initialize_connected_joined(
        input: Inputs<'_, 'data>,
        policy: Policy,
        stage: &crate::skirmish::launch::Staged,
        style: Option<&crate::board_style::Style>,
        process: crate::process_runtime::Handle,
        dispatch: Option<crate::process_dispatch::Seed>,
    ) -> Result<Self, String> {
        stage.launch.validate_roster(true)?;
        process
            .select_connected_seed(policy.seed)
            .map_err(|e| e.to_string())?;
        Self::initialize_joined_inner(
            input,
            policy,
            Some(stage.catalog.clone()),
            None,
            false,
            style,
            crate::compatibility::Mode::StrictV14,
            Some(stage.launch.clone()),
            Some(process),
            dispatch,
            Some(stage),
            None,
            None,
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub fn initialize_joined_inner(
        mut input: Inputs<'_, 'data>,
        policy: Policy,
        supplied_catalog: Option<crate::level_catalog::Catalog>,
        profile_path: Option<std::path::PathBuf>,
        load_mode: bool,
        style: Option<&crate::board_style::Style>,
        compatibility: crate::compatibility::Mode,
        skirmish: Option<SkirmishLaunch>,
        process: Option<crate::process_runtime::Handle>,
        mut dispatch: Option<crate::process_dispatch::Seed>,
        connected: Option<&crate::skirmish::launch::Staged>,
        load_save: Option<&crate::save::SaveFile<'_>>,
        custom_maps_dir: Option<&Path>,
    ) -> Result<Self, String> {
        if !load_mode
            && dispatch
                .as_ref()
                .is_some_and(|seed| (seed.pause.bytes[0] as i8) < 0)
        {
            return Err("Unsupported negative reason0 before World reset".into());
        }
        if let Some(launch) = &skirmish {
            launch.validate_roster(connected.is_some())?;
            let options = crate::skirmish::Options::from_pe(input.image)?;
            let rule = options
                .rules()
                .iter()
                .find(|r| r.kind == launch.objective_kind)
                .ok_or("unknown Skirmish objective")?;
            if launch.target < rule.minimum as f32
                || launch.target > rule.maximum as f32
                || launch.target.fract() != 0.
            {
                return Err("Skirmish target outside original bounds".into());
            }
        }
        if !(0..=2).contains(&input.difficulty) {
            return Err("campaign difficulty outside three levels".into());
        }
        let mut catalog = if let Some(catalog) = supplied_catalog {
            catalog
        } else {
            let mut catalog = crate::campaign_store::load_catalog(input.image, input.scripts)?;
            catalog.reset_progress();
            catalog.unlock_first();
            catalog
        };
        let selected = catalog
            .find_directory(input.scenario.as_bytes())
            .or_else(|| {
                catalog.levels.iter().position(|level| {
                    custom::valid_level(level)
                        && custom::same_directory(level.directory(), input.scenario.as_bytes())
                })
            })
            .ok_or("scenario missing from original level catalog")?;
        let id = catalog.levels[selected].id();
        let is_custom = custom::valid_level(&catalog.levels[selected]);
        let saved_net = load_mode
            && (300000..=300006).contains(&id)
            && !catalog.levels[selected].single_player()
            && catalog.levels[selected]
                .directory()
                .eq_ignore_ascii_case(format!("net{}", id - 300000).as_bytes());
        if skirmish.is_none()
            && !saved_net
            && !is_custom
            && !(200001..=200016).contains(&id)
            && !matches!(id, 100000..=100012 | 400001 | 400002)
        {
            return Err("fresh-city initialization requires a supported scenario, Tutorials 1 through 12, Bonus or Sandbox".into());
        }
        if let Some(launch) = &skirmish {
            if id != launch.level_id
                || catalog.levels[selected].directory() != launch.directory.as_bytes()
                || catalog.levels[selected].single_player()
            {
                return Err(
                    "Skirmish identity does not match selected multiplayer catalog record".into(),
                );
            }
            catalog.levels[selected].set_objective_target(launch.target);
        }
        if !catalog.select(id, skirmish.is_some() || saved_net) {
            return Err("scenario is not a single-player catalog entry".into());
        }
        catalog.difficulty = input.difficulty as u32;
        let resolved_skirmish_map = if let Some(launch) = &skirmish {
            Some(if let Some(stage) = connected {
                stage.map.clone()
            } else {
                crate::skirmish_maps::Catalog::discover_with_custom(
                    input.scripts,
                    input.image.release(),
                    custom_maps_dir,
                )?
                .resolve_launch(input.scripts, &launch.map)?
            })
        } else {
            None
        };
        let skirmish_map = resolved_skirmish_map
            .as_ref()
            .map(|map| map.identity.clone())
            .or_else(|| {
                saved_net.then_some(crate::skirmish_maps::MapIdentity::MaterializedUnknown)
            });
        let configuration = crate::resident::Configuration::before_defaults(
            input.parameters,
            input.timetable,
            input.image,
        )?;
        let startup = if connected.is_some() {
            process
                .as_ref()
                .ok_or("Connected startup has no process seed owner")?
                .reseed_connected_city()
                .map_err(|e| e.to_string())?
        } else if let Some(process) = &process {
            process
                .reseed_city(policy.seed)
                .map_err(|e| e.to_string())?
        } else {
            crate::startup_rng::Snapshot::from_seed(policy.seed)
        };
        let creation = startup.resident_creation(crate::resident::AuxiliaryPool::for_residents());
        let objective = dispatch
            .as_mut()
            .map(|seed| std::mem::take(&mut seed.objective))
            .unwrap_or_default();
        let read = |relative: &str| {
            if let Some(stage) = connected {
                stage.read(relative)
            } else if is_custom {
                custom::read(input.scripts, relative)
            } else {
                crate::stall::read(
                    input.scripts.content_join(relative),
                    crate::stall_site!("scenario/audio file read"),
                )
                .map_err(|e| e.to_string())
            }
        };
        // The world reset copies the process's Block descriptor prestige into
        // the live blocks before any level script creates a business.
        let definitions = crate::initial_conditions::Definitions::after_default_settings(
            input.image,
            &read("DEFAULT/blocksettings.lua")?,
        )?;
        let mut world = Box::new(level_startup::World::fresh_with_definitions(
            input.image,
            input.board,
            configuration,
            creation,
            objective,
            definitions,
        )?);
        world.city.building_parameters =
            crate::building_parameters::BuildingKinds::from_parameters(
                input.parameters,
                input.image,
            )?;
        if let Some(style) = style {
            style.apply_categories(&mut world.categories);
        }
        if let Some(save) = load_save {
            // 4bcb90's preliminary mask-400 scan precedes script preparation.
            // The world reset has removed the current player at this point.
            for section in save.sections.iter().filter(|section| section.tag == 0x400) {
                world.clock.restore_load_timing_record(section.payload)?;
            }
        }
        let mut scripts = level_startup::Scripts::new(input.image)?;
        // Explicit original nested sources. Runtime normalizes their original
        // script names; arbitrary scripts outside this verified stage are rejected.
        for name in [
            "auctioncamera",
            "sound",
            "general",
            "commoditysettings",
            "blocksettings",
            "businesssettings",
            "buildingsettings",
            "default",
        ] {
            scripts.runtime.script_buffer(
                &format!("scripts/default/{name}.lua"),
                &read(&format!("DEFAULT/{name}.lua"))?,
            )?;
        }
        if skirmish.is_some() || saved_net {
            if let Some(stage) = connected {
                scenarios::register_staged_maps(&mut scripts.runtime, &stage.scripts)?;
            } else {
                scenarios::register_maps(&mut scripts.runtime, input.scripts)?;
            }
            let relative = format!("{}/initialpref.lua", input.scenario);
            scripts
                .runtime
                .script_buffer(&format!("scripts/{relative}"), &read(&relative)?)?;
        } else if is_custom {
            custom::register_sources(&mut scripts.runtime, input.scripts, input.scenario)?;
        } else {
            scenarios::register_sources(&mut scripts.runtime, input.scripts)?;
        }
        scripts
            .bindings
            .bind_selected_level(catalog.selected_level());
        // These opaque identities resolve to retained original people meshes;
        // no resident drawing or native graphics-manager pointer is claimed.
        let handles = std::array::from_fn(|i| [(i * 2 + 1) as u32, (i * 2 + 2) as u32]);
        let resident_models = input.people.resident_bindings(&handles)?;
        let mut geometry = crate::building_geometry::BuildingGeometry::new(
            input.board,
            input.file,
            crate::building_models::Models::with_tree_locators(input.tree_locators.as_deref())?,
        );
        if let Some(seed) = dispatch.as_mut() {
            if load_mode {
                seed.world_reset_accumulators();
            } else {
                seed.fresh_reset()?;
            }
        }
        let mut hooks = if let Some(seed) = dispatch.take() {
            world.pause = seed.pause; // SAME process image, before any top-level script.
            Hooks::with_dispatch(seed.tasks, seed.frequency)
        } else {
            Hooks::new()
        };
        hooks.load_script_camera_paths(input.image)?;
        hooks.process = process; // Before top-level, initialize and Level dispatch.
        // Session launches (campaign, Sandbox, Skirmish, network, tutorial
        // and restore) originate after 4b9c3c. The pre-reset boot/flyby
        // invocation instead supplies PC53 to the shared startup contexts.
        let mut procedural_random_state = startup.state(0x617610);
        let mut building_selection = [0; 2];
        let procedural = std::cell::RefCell::new(map_script::procedural::Context {
            random: &mut procedural_random_state,
            selected: &mut building_selection,
        });
        let mut script_random_state = startup.state(0x93aee8);
        let script_random = std::cell::RefCell::new(&mut script_random_state);
        let mut context = world.script_context(
            input.image,
            &resident_models,
            level_startup::HostContext {
                precision: crate::x87::Precision::Pc64,
                accounting_enabled: false,
                difficulty: input.difficulty,
                notifications: false,
                auxiliary_template: policy.auxiliary_prior_bytes,
                category_base: crate::building_geometry::V14_CATEGORY_BASE,
                building_base: 0x591318,
            },
        )?;
        context.script_random = Some(&script_random);
        context.procedural = Some(&procedural);
        let default_hub = read("DEFAULT/hub.lua")?;
        let scenario_hub = read(&format!("{}/hub.lua", input.scenario))?;
        let sources = level_startup::Sources {
            default_hub: &default_hub,
            scenario_name: input.scenario,
            scenario_hub: &scenario_hub,
        };
        // 4ba07d / 4bcd2f: both tutorial starts and restores run the
        // initializer and body before any player instances or saved records.
        scripts.initialize_session(
            sources,
            matches!(id, 100000..=100012),
            &mut world.script_state(&[None; 6]),
            &context,
            &mut geometry,
            &mut hooks,
        )?;
        if let Some(launch) = &skirmish {
            //4ba07d: Level has executed; the extra multiplayer map precedes48cca0.
            let resolved = resolved_skirmish_map
                .as_ref()
                .ok_or("selected Skirmish map absent")?;
            let mut state = world.script_state(&[None; 6]);
            let bindings = &mut scripts.bindings;
            let events = &mut scripts.events;
            scripts.runtime.execute(
                &format!("scripts/maps/{}", launch.map),
                &resolved.bytes,
                &mut |id, args| {
                    bindings.handle(
                        id,
                        args,
                        &mut state,
                        events,
                        &context,
                        &mut geometry,
                        &mut hooks,
                    )
                },
            )?;
            if world.objective.kind != launch.objective_kind
                || world.objective.target != launch.target
            {
                return Err("authored Skirmish objective differs from confirmed setup".into());
            }
        }
        if matches!(id, 100009 | 100012) {
            let hub = read(&format!("{}/hub.lua", input.scenario))?;
            let compact: String = std::str::from_utf8(&hub)
                .map_err(|e| e.to_string())?
                .chars()
                .filter(|c| !c.is_ascii_whitespace())
                .collect();
            let bid = if id == 100009 {
                "Interface.ForcePlayerToBid(a,50*a);"
            } else {
                "Interface.ForcePlayerToBid(a,1181+(500*a)+(g_counter*50));"
            };
            for (name, call) in [
                ("EVENT_AIBid", bid),
                ("EVENT_AIPass", "Interface.ForcePlayerToPass(a);"),
                ("EVENT_AIPullout", "Interface.ForcePlayerToPullOut(a);"),
            ] {
                let declaration = format!("function{name}(a)");
                if compact.matches(&declaration).count() != 1
                    || !compact.contains(&format!("{declaration}{call}end;"))
                {
                    return Err(format!(
                        "forced auction handler{name} is not the audited terminal original shape"
                    ));
                }
                let reference = scripts
                    .runtime
                    .reference_function(name)?
                    .ok_or("forced auction original handler absent")?;
                let identity = scripts.runtime.event_reference_identity(reference);
                scripts.runtime.release_reference(reference)?;
                let (actual_name, body) =
                    identity?.ok_or("forced auction original handler identity unresolved")?;
                if actual_name != name {
                    return Err("forced auction original handler name mismatch".into());
                }
                hooks.forced_auction_handlers.insert(actual_name, body);
            }
        }
        let models = std::mem::take(geometry.registrar_mut());
        let mut roster = level_startup::Roster::new([0; 0x28])?;
        let mut random_registry = crate::player_manager::RandomRegistry {
            process: startup.process,
            head: crate::startup_rng::HEAD,
            tail: crate::startup_rng::TAIL,
        };
        let mut allocation_next = 0x20000000_u32;
        let mut static_rng_tail_next = 0;
        // Original 48ce60 leaves an unregistered setup row with character and
        // kind -1. A save holds rows only for its players, so a load keeps
        // this state in the others, as a new city does.
        let mut unregistered = [0u8; 48];
        unregistered[..8].fill(0xff);
        let mut saved_player_metadata = [unregistered; 6];
        if !load_mode {
            let mut pending = crate::player_script::PendingRoster::default();
            if let Some(launch) = &skirmish {
                for (slot, participant) in launch.participants.iter().enumerate() {
                    pending.records[slot] = crate::player_script::Registration {
                        index: slot as i32,
                        kind: if participant.kind == crate::skirmish::roster::Kind::Human {
                            0
                        } else {
                            1
                        },
                        character: participant.token.unwrap() as i32,
                        difficulty: participant.difficulty,
                    };
                    pending.script_characters[slot] = participant.token.unwrap() as i32;
                }
            } else if matches!(id, 100000..=100012) {
                // Original 4a84cd..4a851b: tutorial players.lua is optional. When
                // absent, 4a6a20 registers slot 0 as kind 0, character 0.
                match crate::stall::read(
                    input
                        .scripts
                        .content_join(format!("{}/players.lua", input.scenario)),
                    crate::stall_site!("scenario/audio file read"),
                ) {
                    Ok(source) => {
                        for registration in crate::player_script::evaluate(
                            input.scenario,
                            &source,
                            input.difficulty,
                        )? {
                            let slot = usize::try_from(registration.index)
                                .map_err(|_| "negative tutorial registration slot")?;
                            *pending
                                .records
                                .get_mut(slot)
                                .ok_or("tutorial registration exceeds six slots")? = registration;
                            pending.script_characters[slot] = registration.character;
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        pending.records[0].kind = 0;
                        pending.records[0].character = 0;
                    }
                    Err(error) => return Err(error.to_string()),
                }
            } else {
                pending.load_normal(
                    input.scenario,
                    &read(&format!("{}/players.lua", input.scenario))?,
                    input.difficulty,
                    i32::try_from(input.selected_character)
                        .map_err(|_| "character index overflow")?,
                )?;
            }
            let names: [&[u8]; 6] = std::array::from_fn(|slot| {
                if let Some(launch) = &skirmish {
                    return launch
                        .participants
                        .get(slot)
                        .map_or(&[][..], |p| p.name.as_slice());
                }
                let record = pending.records[slot];
                if record.kind == 0 {
                    input.profile_name
                } else if record.kind == 1 {
                    input.character_names[record.character as usize].as_slice()
                } else {
                    &[]
                }
            });
            // Native86cea0 rows retain the frontend's character/kind/name,
            // offline peer ID(+40) and4a6a00 difficulty(+44). They also feed
            //485520 appearance and80000 save records independently of Players.
            for ((metadata, registration), name) in saved_player_metadata
                .iter_mut()
                .zip(&pending.records)
                .zip(names)
            {
                metadata[..4].copy_from_slice(&registration.character.to_le_bytes());
                metadata[4..8].copy_from_slice(&registration.kind.to_le_bytes());
                let name = &name[..name
                    .iter()
                    .position(|&byte| byte == 0)
                    .unwrap_or(name.len())];
                if name.len() >= 32 {
                    return Err("frontend player metadata name exceeds field".into());
                }
                metadata[8..8 + name.len()].copy_from_slice(name);
                if let Some(launch) = &skirmish {
                    let peer = if launch
                        .participants
                        .get(registration.index as usize)
                        .is_some_and(|p| p.kind == crate::skirmish::roster::Kind::Ai)
                    {
                        -1i32
                    } else {
                        0
                    };
                    let peer = connected.map_or(peer, |stage| {
                        stage
                            .peers
                            .get(registration.index as usize)
                            .copied()
                            .flatten()
                            .map_or(-1, i32::from)
                    });
                    metadata[40..44].copy_from_slice(&peer.to_le_bytes());
                }
                metadata[44..48].copy_from_slice(&registration.difficulty.to_le_bytes());
            }
            // Explicit fresh host arena: zero-filled allocations and opaque,
            // nonoverlapping logical identities, never native host addresses.
            let mut demand_ready = world.city.ai_demand.ready;
            let scenario_ai = if let Some(stage) = connected {
                stage
                    .scripts
                    .get(&format!("{}/ai.lua", input.scenario).to_ascii_lowercase())
                    .cloned()
            } else if is_custom {
                custom::read_optional(input.scripts, &format!("{}/ai.lua", input.scenario))?
            } else {
                match crate::stall::read(
                    input
                        .scripts
                        .content_join(format!("{}/ai.lua", input.scenario)),
                    crate::stall_site!("scenario/audio file read"),
                ) {
                    Ok(bytes) => Some(bytes),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                    Err(error) => return Err(error.to_string()),
                }
            };
            let cash = world.player_money;
            let roster_allocation_next = std::cell::Cell::new(allocation_next);
            let allocate_roster = |size: usize| -> Result<u32, String> {
                let reference = roster_allocation_next.get();
                let span = u32::try_from(size)
                    .map_err(|_| "player allocation size overflow")?
                    .checked_add(0xfff)
                    .ok_or("player allocation alignment overflow")?
                    & !0xfff;
                roster_allocation_next.set(
                    reference
                        .checked_add(span)
                        .ok_or("player arena exhausted")?,
                );
                Ok(reference)
            };
            roster.initialize_world_with_ownership_allocator(
                &pending,
                crate::player_script::RosterInputs {
                    precision: crate::x87::Precision::Pc64,
                    local_slot: connected.map(|stage| stage.local_slot),
                    names,
                    initial_cash: cash,
                    default_ai: &read("DEFAULT/ai.lua")?,
                    scenario_ai: scenario_ai
                        .as_deref()
                        .map(|bytes| ("scenario/ai.lua", bytes)),
                },
                &mut crate::player_constructor::RosterConstruction {
                    image: input.image,
                    registry: &mut random_registry,
                    global_reset: &mut demand_ready,
                    allocate: &mut |size| {
                        let reference = allocate_roster(size)?;
                        Ok(Some(crate::player_constructor::Allocation {
                            reference,
                            bytes: vec![0; size],
                        }))
                    },
                    external_rng_link: &mut |reference, next| {
                        if reference != crate::startup_rng::TAIL || static_rng_tail_next != 0 {
                            return Err("unexpected external RNG tail during fresh roster".into());
                        }
                        static_rng_tail_next = next;
                        Ok(())
                    },
                },
                &mut world,
                input.difficulty,
                allocate_roster,
            )?;
            allocation_next = roster_allocation_next.get();
            world.city.ai_demand.ready = demand_ready;
            let mut ownership_lists = std::mem::take(&mut roster.ai_ownership);
            let ownership_catalog = world.catalog.info.clone();
            // Retain script-authored values before the native ownership reset.
            let authored_rights = std::array::from_fn(|index| {
                let row = &world.categories[index];
                (
                    row[0x05],
                    u32::from_le_bytes(row[0x78..0x7c].try_into().unwrap()),
                )
            });
            let ownership_result =
                roster.initialize_ownership(&mut world, input.image, &mut |ownership, event| {
                    use crate::category_ownership::Seam;
                    match event {
                        Seam::AccountPosted(posting) if posting.amount == 0. => Ok(()),
                        Seam::BuildingAppearance { building } => {
                            // Initial scene submission materializes these retained records.
                            hooks.notifications.push((0x485520, building));
                            Ok(())
                        }
                        Seam::AiOwnershipLists { player } => crate::ai_ownership::maintain_player(
                            &mut ownership_lists,
                            &mut ownership.players[player],
                            ownership.categories,
                            ownership.buildings,
                            ownership.businesses,
                            input.image,
                            &ownership_catalog,
                            |size| {
                                let reference = allocation_next;
                                let span = u32::try_from(size)
                                    .map_err(|_| "ownership allocation size overflow")?
                                    .checked_add(0xfff)
                                    .ok_or("ownership allocation alignment overflow")?
                                    & !0xfff;
                                allocation_next = allocation_next
                                    .checked_add(span)
                                    .ok_or("ownership allocation arena exhausted")?;
                                Ok(reference)
                            },
                        ),
                        Seam::NativeUiCall {
                            address: 0x41f410, ..
                        } => {
                            hooks.notifications.push((0x41f410, 0));
                            Ok(())
                        }
                        other => Err(format!(
                            "initial player-owned category needs host boundary {other:?}"
                        )),
                    }
                });
            roster.ai_ownership = ownership_lists;
            ownership_result?;
            compatibility.repair_startup_rights(
                id,
                load_mode,
                &authored_rights,
                &mut world.categories,
            );
        }
        crate::traffic::road::routes::RoadRoutes::from_bytes(
            &input.road_routes,
            world.road_network.road_segment_count as u32,
        )?;
        let mut vehicle_template = policy.auxiliary_prior_bytes;
        let road_traffic = crate::traffic::road::runtime::RoadTraffic::fresh(
            input.image,
            world.road_network.entry_count,
            [startup.state(0x6744c0), 0x343fd, 0x269ec3],
            &mut vehicle_template,
            0x10020000,
            &mut input.vehicle_models,
        )?;
        crate::category_reset::refresh_prestige(
            &mut world.city.categories,
            &world.city.definitions.reset_values(),
        );
        let mut population = crate::level_runtime::Population::new(
            &world,
            input.image,
            input.board,
            input.parameters,
            &resident_models,
            &input.people,
        )?;
        // Original48de60 consumes the values retained by difficulty application.
        world
            .settings
            .selected_income()
            .reset_income(&mut hooks.utilities, &mut population.properties);
        // Original4ba148 resets shared metrics before the demand/space refresh.
        {
            let city = &mut world.city;
            let players: Vec<_> = roster.manager.players.iter().collect();
            crate::player_metrics::reset(
                &mut city.ai_neighbors,
                &mut city.ownership_refresh_counter,
                &mut population.business_counts,
                &mut population.market,
                &players,
                &city.categories,
                &city.ledgers.businesses,
                &city.ledgers.residents,
                input.image,
            )?;
        }
        // Original fresh-start4ba14d rebuilds demand after resident/player
        // setup and income reset, before the post-start player callback loop.
        {
            let city = &mut world.city;
            city.ai_demand.rebuild(
                &city.ledgers.residents,
                &city.ledgers.businesses,
                &city.buildings,
                &city.catalog.info,
                &city.catalog.products,
                &city.commodities.rows,
                input.image,
            )?;
            crate::ai_space::refresh_all(
                &mut city.category_footprints,
                &city.categories,
                input.image,
            )?;
        }
        let mut history = crate::player_history::State::default();
        let transport = crate::traffic::scene::Scene::fresh(
            input.image,
            [startup.state(0x659338), 0x343fd, 0x269ec3],
        )?;
        let train_routes = input.transport_models.routes()?;
        if !load_mode {
            if let Some(process) = &hooks.process {
                process
                    .set_live_player_rng_nodes(roster.manager.registered_rng_count())
                    .map_err(|e| e.to_string())?;
            }
            let accounts = roster.account_prefixes(&world.city)?;
            for _ in 0..=world.clock.hour() {
                population.sample_history(&mut history, &world.city, &accounts, input.image)?;
            }
        }
        Ok(Self {
            building_styles: input
                .era_styles
                .get(crate::building_styles::bank(world.clock.calendar[2]))
                .ok_or("fresh era leaves original style banks")?
                .clone(),
            era_styles: input.era_styles,
            player_style_indices: input.image.player_appearance()?,
            difficulty: input.difficulty as usize,
            // The original sixteen campaign registrations use mode2.
            tutorial_state: u8::from(matches!(id, 100000..=100012)),
            catalog,
            skirmish_map,
            campaign_profile: profile_path,
            setup: None,
            connected: None,
            network_command_timer: None,
            world,
            scripts,
            models,
            people: input.people,
            resident_models,
            hooks,
            policy,
            roster,
            random_registry,
            script_random_state,
            procedural_random_state,
            credit_random_state: startup.state(0x8b06e8),
            particle_random_state: startup.state(0x68c028),
            demolition_effects: crate::demolition_effect::Manager::new(startup.state(0x940cf8)),
            demolition_points: vec![],
            build_random_state: startup.state(0x560a08),
            window_texture: crate::window_texture::WindowTexture::new(
                startup.state(crate::window_texture::RNG_REFERENCE),
            ),
            pulse_lights: crate::pulse_lights::PulseLights::from_original(input.image)?,
            chimney_smoke: crate::chimney_smoke::Smoke::new(
                startup.state(crate::chimney_smoke::RNG_REFERENCE),
                &[],
            ),
            allocation_next,
            static_rng_tail_next,
            event_cards: crate::event_cards::Deck::new([
                startup.state(0x5607f0),
                0x343fd,
                0x269ec3,
            ]),
            population,
            history,
            road_traffic,
            vehicle_models: input.vehicle_models,
            transport_models: input.transport_models,
            transport,
            train_routes,
            road_routes: input.road_routes,
            live_commands: crate::live_commands::Queue::default(),
            restored_notices: crate::notifications::Queue::default(),
            restored_presentation: Vec::new(),
            building_selection,
            saved_cameras: None,
            saved_player_metadata,
            session_option_word: fresh_session_option_word(
                id,
                is_custom,
                skirmish.is_some(),
                connected.is_some(),
            ),
            saved_logic_mode: None,
            script_directory: input.scripts.to_path_buf(),
            result_presentation: None,
        })
    }
}

/// Recorded UI work is retained for a later presenter, never treated as applied.
/// Non-city ownership, new-resident events and cash charges fail explicitly.
pub struct Hooks {
    pub script_camera: Option<Box<crate::camera::script_api::Handler>>,
    pub script_camera_result: bool,
    script_camera_state: Option<crate::camera::script_api::State>,
    process: Option<crate::process_runtime::Handle>,
    /// Only an audited original terminal forced-auction EVENT invocation.
    forced_auction_allowed: bool,
    pub forced_auction_handlers: std::collections::BTreeMap<String, Vec<u8>>,
    pub notifications: Vec<(u32, usize)>,
    pub commands: Vec<(level_script::Command, Vec<Value>)>,
    // Worker-side metadata uses the same four-record admission as presentation.
    script_prompts: std::cell::RefCell<(usize, crate::prompt_queue::State)>,
    pub script_prompt_closes: Vec<usize>,
    pub utilities: economy::Utilities,
    pub frequency: crate::timers::CalendarFrequency,
    pub timers: Vec<crate::timers::Task>,
}
impl Default for Hooks {
    fn default() -> Self {
        Self::new()
    }
}
impl Hooks {
    /// Finish hides messages without invoking their dismissal catches.
    pub fn end_prompts(&mut self) {
        *self.script_prompts.borrow_mut() = (self.commands.len(), Default::default());
    }
    pub fn script_prompt(&self) -> Option<crate::prompt_queue::Request> {
        let mut metadata = self.script_prompts.borrow_mut();
        let (seen, state) = &mut *metadata;
        for (command, arguments) in &self.commands[*seen..] {
            if matches!(
                command,
                level_script::Command::Prompt | level_script::Command::TutorialMessage
            ) && let Ok(request) = crate::prompt_queue::script_request(
                arguments,
                true,
                matches!(command, level_script::Command::Prompt),
            ) {
                state.submit(request);
            }
        }
        *seen = self.commands.len();
        state.request()
    }
    pub fn close_script_prompt(&mut self, notify_presenter: bool) {
        // Continuations enqueue their requests before the old head is freed.
        if self.script_prompt().is_none() {
            return;
        }
        self.script_prompts.borrow_mut().1.dismiss_with(|_, _| {});
        if notify_presenter {
            self.script_prompt_closes.push(self.commands.len());
        }
    }
    pub fn load_script_camera_paths(
        &mut self,
        image: &crate::pe::PeImage<'_>,
    ) -> Result<(), String> {
        self.script_camera_state
            .as_mut()
            .ok_or("script camera already installed")?
            .load_paths(image)
    }
    pub(crate) fn headless_script_camera(&self) -> Option<&crate::camera::script_api::State> {
        if self.script_camera.is_some() {
            None
        } else {
            self.script_camera_state.as_ref()
        }
    }
    pub fn take_script_camera_state(&mut self) -> Result<crate::camera::script_api::State, String> {
        self.script_camera_state
            .take()
            .ok_or_else(|| "script camera already installed".into())
    }
    /// Move, never mirror, the initializer camera values and executable paths.
    /// A failed transfer stops installation; it cannot resume a stale fallback.
    pub fn install_script_camera(
        &mut self,
        mut handler: Box<crate::camera::script_api::Handler>,
    ) -> Result<(), String> {
        let state = self.take_script_camera_state()?;
        let result = handler(state.into_request());
        self.script_camera = Some(handler);
        result.map(|_| ())
    }
    pub fn new() -> Self {
        Self::with_dispatch(
            crate::timers::startup_tasks([0; 20]),
            crate::timers::CalendarFrequency {
                frequency: 0.,
                calendar_timer: None,
                logic_timer: None,
            },
        )
    }
    fn with_dispatch(
        timers: Vec<crate::timers::Task>,
        frequency: crate::timers::CalendarFrequency,
    ) -> Self {
        Self {
            process: None,
            script_camera: None,
            script_camera_state: Some(Default::default()),
            script_camera_result: false,
            forced_auction_allowed: false,
            forced_auction_handlers: Default::default(),
            notifications: vec![],
            commands: vec![],
            script_prompts: Default::default(),
            script_prompt_closes: vec![],
            utilities: economy::Utilities::new([0; 4]),
            frequency,
            timers,
        }
    }
}
impl business_pool::BusinessPoolHooks for Hooks {
    fn owner_transfer(
        &mut self,
        slot: usize,
        record: &mut [u8; 0x220],
        owner: u32,
    ) -> Result<(), String> {
        if owner != 0 {
            return Err("fresh-city preview cannot transfer business to player".into());
        }
        record[0xa] = 0;
        self.notifications.push((0x462b00, slot));
        Ok(())
    }
    fn notify(&mut self) -> Result<(), String> {
        self.notifications.push((0x41f410, 0));
        Ok(())
    }
}
impl map_script::Hooks for Hooks {
    fn building_appearance(&mut self, slot: usize, _: &mut [u8; 0x394]) -> Result<(), String> {
        self.notifications.push((0x485520, slot));
        Ok(())
    }
    fn building_created(&mut self, slot: usize) -> Result<(), String> {
        self.notifications.push((0x471d50, slot));
        Ok(())
    }
    fn binding_call(
        &mut self,
        call: business_binding::Call,
        world: &mut business_binding::World<'_>,
    ) -> Result<(), String> {
        match call {
            business_binding::Call::ChargeUtilities { business } => {
                world.assess_binding_utilities(business, &mut self.utilities)?;
            }
            business_binding::Call::PayUtilityOwners => {
                self.utilities.pay_owners(&mut [], 1.)?;
            }
            business_binding::Call::RefreshBuilding { building } => {
                self.notifications.push((0x4450a0, building))
            }
            _ => {
                return Err(format!(
                    "fresh-city preview requires unimplemented binding call {call:?}"
                ));
            }
        }
        Ok(())
    }
    fn stock_charge(&mut self, _: &mut [u8; 0x220], _: f32) -> Result<(), String> {
        Err("fresh-city preview cannot charge a player account".into())
    }
}
impl level_script::Hooks for Hooks {
    fn begin_prompt_dismiss(&mut self) -> Result<Option<i32>, String> {
        self.command(level_script::Command::TutorialDismissPrompt, &[])?;
        Ok(self
            .script_prompt()
            .map(|request| request.dismissal_id as i32))
    }
    fn finish_prompt_dismiss(&mut self) -> Result<(), String> {
        self.close_script_prompt(true);
        Ok(())
    }
    fn performance8b26cc(&mut self) -> Result<i32, String> {
        self.process
            .as_ref()
            .ok_or("Game.performance process owner absent")?
            .performance8b26cc()
            .map_err(|e| e.to_string())
    }
    fn set_performance8b26cc(&mut self, value: i32) -> Result<(), String> {
        self.process
            .as_ref()
            .ok_or("Game.performance process owner absent")?
            .set_performance8b26cc(value)
            .map_err(|e| e.to_string())
    }
    fn pause_timers(&mut self, event: crate::pause::Timers) -> Result<(), String> {
        event.apply(&mut self.timers);
        Ok(())
    }
    fn calendar_timers(
        &mut self,
    ) -> (
        &mut crate::timers::CalendarFrequency,
        &mut [crate::timers::Task],
    ) {
        (&mut self.frequency, &mut self.timers)
    }
    fn camera_mode(&mut self, arguments: &[Value]) -> Result<(), String> {
        if !self.script_camera_result
            && let Some(camera) = &mut self.script_camera
        {
            let [Value::Number(mode), Value::Number(target)] = arguments else {
                return Err("Camera.SetMode arguments changed".into());
            };
            camera(crate::camera::script_api::Request::Mode {
                mode: crate::economy::ftol_low_word(*mode) as u32,
                target: crate::economy::ftol_low_word(*target) as u32,
            })?;
            return Ok(());
        }
        let (command, args) = level_script::camera::command(arguments)?;
        self.command(command, args)
    }
    fn camera_mode_with_state(
        &mut self,
        arguments: &[Value],
        state: &level_script::State<'_>,
    ) -> Result<(), String> {
        if !self.script_camera_result
            && self.script_camera.is_some()
            && let [Value::Number(mode), Value::Number(target)] = arguments
            && crate::economy::ftol_low_word(*mode) == 13
        {
            let selected = crate::camera::script_api::selected_business(
                state.businesses,
                state.buildings,
                state.categories,
                crate::economy::ftol_low_word(*target) as u32,
            )?;
            return self
                .camera(crate::camera::script_api::Request::Building(selected))
                .map(|_| ());
        }
        self.camera_mode(arguments)
    }
    fn camera_view(&mut self, plan: bool) -> Result<(), String> {
        if let Some(camera) = &mut self.script_camera {
            camera(crate::camera::script_api::Request::View(if plan {
                3
            } else {
                0
            }))?;
            Ok(())
        } else {
            self.command(
                if plan {
                    level_script::Command::TutorialPlanView
                } else {
                    level_script::Command::TutorialCityView
                },
                &[],
            )
        }
    }
    fn camera(
        &mut self,
        request: crate::camera::script_api::Request,
    ) -> Result<Option<f64>, String> {
        if let Some(camera) = &mut self.script_camera {
            camera(request)
        } else {
            self.script_camera_state
                .as_mut()
                .ok_or("script camera authority already transferred")?
                .apply(request)
        }
    }
    fn command(
        &mut self,
        command: level_script::Command,
        arguments: &[Value],
    ) -> Result<(), String> {
        if matches!(command, level_script::Command::ForcedAuction { .. })
            && !self.forced_auction_allowed
        {
            return Err(
                "forced auction requires an audited original terminal event handler".into(),
            );
        }
        self.commands.push((command, arguments.to_vec()));
        Ok(())
    }
}

impl crate::process_runtime::SequenceSession for Session<'_> {
    fn clock_mut(&mut self) -> &mut crate::clock::Clock {
        &mut self.world.clock
    }
}

#[cfg(test)]
mod build_acceptance_tests {
    use super::{accept_live, refused_for_cash};
    #[test]
    fn unaffordable_build_keeps_accept_live_and_is_refused_on_submit() {
        // Accept ignores cash; only a lock, an illegal plate or no model disable it.
        assert!(accept_live(false, true, true));
        assert!(!accept_live(true, true, true));
        assert!(!accept_live(false, false, true));
        assert!(!accept_live(false, true, false));
        // A submitted reply that 48a6d0 refused carries submitted=false.
        assert!(refused_for_cash(false, true, false));
        assert!(!refused_for_cash(true, true, true));
        assert!(!refused_for_cash(false, true, true));
        assert!(!refused_for_cash(false, false, false));
    }
}

#[cfg(test)]
mod business_agreement_tests {
    use super::{HOTEL_BUSINESS_TYPE, initialized_business_agrees};

    /// Synthetic business record and catalog row: only the words the check reads.
    fn record(discriminator: u32, business_type: u32) -> ([u8; 8], [u8; 0x74]) {
        let mut business = [0; 8];
        business[..4].copy_from_slice(&discriminator.to_le_bytes());
        business[4..].copy_from_slice(&business_type.to_le_bytes());
        let mut info = [0; 0x74];
        info[0xc..0x10].copy_from_slice(&discriminator.to_le_bytes());
        (business, info)
    }

    #[test]
    fn ordinary_retail_and_landscape_match_their_building_kind() {
        for (building_kind, discriminator) in [(0u8, 0u32), (2, 2)] {
            let (business, info) = record(discriminator, 5);
            assert!(initialized_business_agrees(
                building_kind,
                5,
                &business,
                &info
            ));
        }
        let (business, info) = record(0, 5);
        assert!(!initialized_business_agrees(1, 5, &business, &info));
        assert!(!initialized_business_agrees(2, 5, &business, &info));
        let (business, mut info) = record(0, 5);
        info[0xc] = 2;
        assert!(!initialized_business_agrees(0, 5, &business, &info));
    }

    /// The Hotel is planned as a residential building (kind 1) but its catalog
    /// row carries the retail discriminator, so the record the allocator
    /// writes for it reads 0 in a kind 1 building.
    #[test]
    fn hotel_is_a_retail_record_in_a_residential_building() {
        let (business, info) = record(0, HOTEL_BUSINESS_TYPE);
        assert!(initialized_business_agrees(
            1,
            HOTEL_BUSINESS_TYPE,
            &business,
            &info
        ));
        // Any other building kind is still a mismatch for the Hotel.
        for building_kind in [0, 2, 3] {
            assert!(!initialized_business_agrees(
                building_kind,
                HOTEL_BUSINESS_TYPE,
                &business,
                &info
            ));
        }
        // A catalog row that disagrees with the record is still refused.
        let (business, mut info) = record(0, HOTEL_BUSINESS_TYPE);
        info[0xc] = 2;
        assert!(!initialized_business_agrees(
            1,
            HOTEL_BUSINESS_TYPE,
            &business,
            &info
        ));
    }
}

#[cfg(test)]
mod script_bindings_tests;

#[cfg(test)]
mod older_content_tests;

#[cfg(test)]
mod era_style_tests {
    use super::*;

    #[test]
    fn missing_era_files_preserve_cumulative_styles() {
        let root = tempfile::tempdir().unwrap();
        // Invented parameter data, with gaps both before and after a reset.
        std::fs::write(
            root.path().join("1930.prm"),
            "TexturePrestigeRanking STONE3 LOW\n",
        )
        .unwrap();
        std::fs::write(
            root.path().join("1950.prm"),
            "TexturePrestigeRanking STONE6 LOW\n",
        )
        .unwrap();
        std::fs::write(
            root.path().join("1970.prm"),
            "TexturePrestigeRanking RESET\nTexturePrestigeRanking GLASS2 HIGH\n",
        )
        .unwrap();
        let styles = load_era_styles(root.path()).unwrap();
        assert_eq!(styles[0].qualities[0].len(), 1);
        assert_eq!(styles[1].qualities, styles[0].qualities);
        assert_eq!(styles[2].qualities[0].len(), 2);
        assert_eq!(styles[3].qualities, styles[2].qualities);
        assert!(styles[4].qualities[0].is_empty());
        assert_eq!(styles[4].qualities[2].len(), 1);
        for bank in &styles[5..] {
            assert_eq!(bank.qualities, styles[4].qualities);
        }
        let empty = tempfile::tempdir().unwrap();
        assert!(
            load_era_styles(empty.path())
                .unwrap()
                .iter()
                .all(|bank| bank.qualities.iter().all(Vec::is_empty))
        );
    }

    #[test]
    fn malformed_or_unreadable_era_files_still_fail() {
        let root = tempfile::tempdir().unwrap();
        for year in (1930..=2000).step_by(10) {
            std::fs::write(root.path().join(format!("{year}.prm")), "").unwrap();
        }
        let path = root.path().join("2000.prm");
        std::fs::write(&path, "TexturePrestigeRanking UNKNOWN LOW").unwrap();
        assert!(load_era_styles(root.path()).is_err());
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(load_era_styles(root.path()).is_err());
    }
}
