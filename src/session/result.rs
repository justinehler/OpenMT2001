//! Original result hubs execute in the retained scenario VM and city.
use super::{CommandAssets, Session};
use crate::content_path::ContentPath as _;
use crate::game_data::credits::{CREDITS, Credits};
use crate::{business_binding, level_script, level_startup, lua4::Value, outcome_notice::Sequence};

/// One original4b1b20 record: optional localized heading plus up to five
/// ASCII names from mc.exe, converted to the original font glyph indices.
#[derive(Clone, Debug)]
pub struct CreditRow {
    pub heading_id: Option<u32>,
    pub names: Vec<Vec<u8>>,
}

#[derive(Clone, Debug)]
pub struct ResultPresentation {
    pub sequence: Sequence,
    pub characters: (u32, u32),
    pub flyby: Option<String>,
    pub fireworks: Option<u32>,
    /// Original 4b16d0 uses its own global RNG node at 68c028.
    pub fireworks_seed: Option<u32>,
    /// Native 4b3230 calls 445ca0 for each category and reads the owning
    /// player's +150 character kind to select its corner texture.
    pub medallion_characters: [Option<u8>; 52],
    pub cut_scene_identifier: Option<u32>,
    /// 4dad10/4b17b0 copies a C string into the same +18 title buffer.
    pub cut_scene_string: Option<Vec<u8>>,
    pub logos: bool,
    pub cut_scene_end_requested: bool,
    pub cut_scene_unhandled: bool,
    /// Invalidates the presentation cache when either title setter replaces it.
    pub title_revision: u64,
    pub credits: bool,
    /// Original4b1bc0 constructs 21 fixed rows plus 11 shuffled entries.
    pub credit_rows: usize,
    pub credit_lines: Vec<CreditRow>,
    pub bypass_enabled: bool,
    pub fixed_camera: bool,
    /// Presence of the last FlybyEnded catch, independent of its Lua return.
    pub flyby_ended_handled: bool,
    pub end_requested: Option<u32>,
}

impl ResultPresentation {
    pub fn new(sequence: Sequence, characters: (u32, u32)) -> Self {
        Self {
            sequence,
            characters,
            flyby: None,
            fireworks: None,
            fireworks_seed: None,
            medallion_characters: [None; 52],
            cut_scene_identifier: None,
            cut_scene_string: None,
            logos: false,
            cut_scene_end_requested: false,
            cut_scene_unhandled: false,
            title_revision: 0,
            credits: false,
            credit_rows: 0,
            credit_lines: Vec::new(),
            bypass_enabled: true,
            fixed_camera: false,
            flyby_ended_handled: false,
            end_requested: None,
        }
    }
    /// Original4dad30/4b17e0 loads these IDs through the active language
    /// bank into the result text buffer. The localized glyph bytes are owned
    /// by the presentation host, so this remains an ID rather than an English
    /// string embedded in simulation state.
    pub fn text_id(&self) -> Option<u32> {
        match self.cut_scene_identifier {
            Some(1) => Some(0x6e7),
            Some(2) => Some(0x6e8),
            Some(3) => Some(0x6e9),
            _ => None,
        }
    }
    pub fn has_title(&self) -> bool {
        self.text_id().is_some()
            || self
                .cut_scene_string
                .as_ref()
                .is_some_and(|s| !s.is_empty())
    }
    /// Applies the retained script state whenever the presentation owner receives
    /// a result snapshot, before servicing its next 50 Hz tick.
    pub fn update_controller(&self, controller: &mut crate::result_controller::Controller) {
        controller.set_text_present(self.has_title());
        controller.set_bypass(self.bypass_enabled);
        controller.set_logos(self.logos);
        if self.cut_scene_end_requested {
            controller.request_end();
        }
    }
    pub fn apply(&mut self, command: &level_script::Command, args: &[Value]) -> Result<(), String> {
        let number = |index: usize| -> Result<u32, String> {
            match args.get(index) {
                Some(Value::Number(value))
                    if value.is_finite() && *value >= 0. && *value <= u32::MAX as f64 =>
                {
                    Ok(*value as u32)
                }
                _ => Err("result script argument is not an unsigned number".into()),
            }
        };
        match command {
            level_script::Command::ResultFlyby => {
                let [Value::Bytes(path)] = args else {
                    return Err("result flyby path is missing".into());
                };
                let path =
                    std::str::from_utf8(path).map_err(|_| "result flyby path is not UTF-8")?;
                let name = path.replace('\\', "/");
                if !name
                    .to_ascii_lowercase()
                    .starts_with("gamedata/cut_scenes/")
                    || name.split('/').any(|component| component == "..")
                {
                    return Err("result flyby path leaves original cut scenes".into());
                }
                self.flyby = Some(name);
            }
            level_script::Command::ResultCameraMode => self.fixed_camera = number(0)? == 3,
            level_script::Command::ResultFireworks => self.fireworks = Some(number(0)?),
            level_script::Command::ResultCutSceneIdentifier => {
                let [Value::Number(value)] = args else {
                    return Err("result title identifier is missing".into());
                };
                // 4dad30 ignores identifiers outside 1..3 after native FTOL.
                let identifier = crate::economy::ftol_low_word(*value) as u32;
                if (1..=3).contains(&identifier) {
                    self.cut_scene_identifier = Some(identifier);
                    self.cut_scene_string = None;
                    self.title_revision = self.title_revision.wrapping_add(1);
                }
            }
            level_script::Command::ResultCutSceneString => {
                let [Value::Bytes(text)] = args else {
                    // The original dereferences a null tostring pointer here.
                    return Err("cutscene title must convert to a string".into());
                };
                let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
                self.cut_scene_string = Some(text[..end].to_vec());
                self.cut_scene_identifier = None;
                self.title_revision = self.title_revision.wrapping_add(1);
            }
            level_script::Command::ResultEndCutScene => self.cut_scene_end_requested = true,
            level_script::Command::ResultLogos => {
                let [value] = args else {
                    return Err("result logos argument is missing".into());
                };
                // 4dad90 tests lua_tostring's pointer, including zero/empty text.
                self.logos = matches!(value, Value::Bytes(_));
            }
            level_script::Command::ResultCredits => {
                // 4dadb0 tests the pointer returned by lua_tostring, including
                // empty strings and numeric zero. The C boundary owns coercion.
                let [value] = args else {
                    return Err("result credits argument is missing".into());
                };
                self.credits = matches!(value, Value::Bytes(_));
                self.credit_rows = if self.credits { CREDIT_ROWS } else { 0 };
            }
            level_script::Command::ResultEnableBypass => self.bypass_enabled = true,
            level_script::Command::ResultDisableBypass => self.bypass_enabled = false,
            level_script::Command::ResultEnd => {
                if number(0)? != 1 {
                    return Err("result Game.End did not request level completion".into());
                }
                self.end_requested = Some(number(1)?);
            }
            _ => return Err("non-result command reached result presentation".into()),
        }
        Ok(())
    }
}

impl Session<'_> {
    pub fn result_presentation(&self) -> Option<&ResultPresentation> {
        self.result_presentation.as_ref()
    }

    pub fn begin_result_sequence(
        &mut self,
        sequence: Sequence,
        characters: (u32, u32),
        assets: &CommandAssets<'_, '_>,
    ) -> Result<(), String> {
        if self.result_presentation.is_some() {
            return Err("result sequence already active".into());
        }
        self.scripts.runtime.retire_on_end(false);
        let folder = match sequence {
            Sequence::Win => "WIN_SEQUENCE",
            Sequence::Lose => "LOSE_SEQUENCE",
            Sequence::Complete => "COMPLETE_SEQUENCE",
        };
        let path = self
            .script_directory
            .content_join(folder)
            .content_join("hub.lua");
        let source = crate::stall::read(&path, crate::stall_site!("scenario script file read"))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let medallions = self.landlord_medallion_characters()?;
        let mut presentation = ResultPresentation::new(sequence, characters);
        presentation.medallion_characters = medallions;
        self.result_presentation = Some(presentation);
        self.hooks.script_camera_result = true;
        let result = self.run_result(
            &format!("{folder}/hub.lua"),
            Some(&source),
            &["EVENTINITIALISE_Level", "EVENT_Level"],
            assets,
        );
        if result.is_err() {
            self.result_presentation = None;
            self.hooks.script_camera_result = false;
        }
        result?;
        Ok(())
    }

    /// Native4b1f82 calls4b1bc0 on the 50Hz title-fade tick where phase1
    /// enters phase12 (tick256 in the original 32-row trace). The UI sends
    /// that edge to this owning worker; only here do row RNG and names advance.
    pub fn construct_result_credits(
        &mut self,
        image: &crate::pe::PeImage<'_>,
    ) -> Result<(), String> {
        let presentation = self
            .result_presentation
            .as_ref()
            .ok_or("result credits without sequence")?;
        if presentation.sequence != Sequence::Complete
            || !presentation.credits
            || !presentation.credit_lines.is_empty()
        {
            return Err("result credits constructor outside its single COMPLETE edge".into());
        }
        let lines = credit_lines(image, &mut self.credit_random_state)?;
        if lines.len() != presentation.credit_rows {
            return Err("native result credit count changed".into());
        }
        self.result_presentation
            .as_mut()
            .ok_or("result credits lost")?
            .credit_lines = lines;
        Ok(())
    }

    pub fn dispatch_result_event(
        &mut self,
        name: &str,
        assets: &CommandAssets<'_, '_>,
    ) -> Result<(), String> {
        if self.result_presentation.is_none() {
            return Err("result event without active sequence".into());
        }
        if !matches!(name, "FlybyEnded" | "CutSceneEnded") {
            return Err("unsupported result event".into());
        }
        if name == "CutSceneEnded" && !has_cut_scene_end_handler(&mut self.scripts.runtime)? {
            // 4b1ef4 calls finish(false,0) only when the handler is absent.
            // The UI owner finishes teardown after the closing dispatch reply.
            self.result_presentation
                .as_mut()
                .ok_or("cutscene state lost")?
                .cut_scene_unhandled = true;
            return Ok(());
        }
        self.run_result(name, None, &[name], assets)
    }

    pub fn run_result(
        &mut self,
        label: &str,
        source: Option<&[u8]>,
        events: &[&str],
        assets: &CommandAssets<'_, '_>,
    ) -> Result<(), String> {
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
        let result = (|| {
            for index in 0..geometry.registrar().models.len() {
                geometry.retain_model(
                    crate::building_geometry::RegisteredModel::from_definition(
                        index as u32 + 1,
                        &geometry.registrar().models[index].definition,
                    )?,
                )?;
            }
            let players: Vec<_> = self
                .roster
                .manager
                .players
                .iter()
                .map(|p| {
                    Some(business_binding::Player {
                        identity: p.reference,
                        kind: u32::from_le_bytes(p.bytes[0x154..0x158].try_into().unwrap()),
                    })
                })
                .collect();
            let before = self.hooks.commands.len();
            if let Some(source) = source {
                self.scripts
                    .runtime
                    .execute(label, source, &mut |id, args| {
                        self.scripts.bindings.handle(
                            id,
                            args,
                            &mut self
                                .world
                                .script_state(&players)
                                .with_current_player(self.roster.status.current_player),
                            &mut self.scripts.events,
                            &context,
                            &mut geometry,
                            &mut self.hooks,
                        )
                    })?;
            }
            for event in events {
                if *event == "EVENTINITIALISE_Level" || *event == "EVENT_Level" {
                    self.scripts.runtime.call(event, &[0.], &mut |id, args| {
                        self.scripts.bindings.handle(
                            id,
                            args,
                            &mut self
                                .world
                                .script_state(&players)
                                .with_current_player(self.roster.status.current_player),
                            &mut self.scripts.events,
                            &context,
                            &mut geometry,
                            &mut self.hooks,
                        )
                    })?;
                    if *event == "EVENTINITIALISE_Level"
                        && self
                            .result_presentation
                            .as_ref()
                            .is_some_and(|result| result.sequence != Sequence::Lose)
                    {
                        if self.world.clock.hour() != 21 {
                            return Err("result hub Calendar setter did not select hour21".into());
                        }
                    }
                } else {
                    let handled = self
                        .scripts
                        .dispatch_catch_event(
                            (event, 0),
                            &mut self
                                .world
                                .script_state(&players)
                                .with_current_player(self.roster.status.current_player),
                            &context,
                            &mut geometry,
                            &mut self.hooks,
                        )?
                        .is_some();
                    if *event == "FlybyEnded" {
                        self.result_presentation
                            .as_mut()
                            .ok_or("result state lost")?
                            .flyby_ended_handled = handled;
                    }
                }
            }
            let presentation = self
                .result_presentation
                .as_mut()
                .ok_or("result state lost")?;
            let already_ended = presentation.end_requested.is_some();
            for (command, args) in &self.hooks.commands[before..] {
                presentation.apply(command, args)?;
                if matches!(command, level_script::Command::ResultCredits) && presentation.credits {
                    presentation.credit_rows =
                        credit_row_count(assets.image.game_data()?.get(CREDITS).ok())?;
                }
                if matches!(command, level_script::Command::ResultFireworks) {
                    presentation.fireworks_seed = Some(self.particle_random_state);
                }
            }
            if !already_ended && presentation.end_requested.is_some() {
                //4ba1d0 samples all six history series before showing the
                //stopped graph, including a partial final day.
                let accounts = self.roster.account_prefixes(&self.world.city)?;
                self.population.sample_history(
                    &mut self.history,
                    &self.world.city,
                    &accounts,
                    assets.image,
                )?;
            }
            Ok(())
        })();
        self.models = std::mem::take(geometry.registrar_mut());
        result
    }
}

fn has_cut_scene_end_handler(runtime: &mut crate::lua4::Runtime) -> Result<bool, String> {
    let Some(reference) = runtime.reference_function("CATCHEVENT_CutSceneEnded")? else {
        return Ok(false);
    };
    runtime.release_reference(reference)?;
    Ok(true)
}

/// One title, eleven programmers and twenty fixed records.
const CREDIT_ROWS: usize = 32;

/// Rows the credit sequence will show: the supplied list, or the single note
/// that stands in for it.
fn credit_row_count(supplied: Option<&Credits>) -> Result<usize, String> {
    Ok(match supplied {
        Some(_) => CREDIT_ROWS,
        None => credits_note()?.len(),
    })
}

/// The engine does not carry the names, so without them it says where they are.
fn credits_note() -> Result<Vec<CreditRow>, String> {
    Ok(vec![CreditRow {
        heading_id: None,
        names: crate::engine_wording::CREDITS_NOTE
            .iter()
            .map(|line| credit_glyphs(line.as_bytes()))
            .collect::<Result<_, _>>()?,
    }])
}

fn credit_glyphs(name: &[u8]) -> Result<Vec<u8>, String> {
    name.iter()
        .map(|&value| {
            value
                .checked_sub(32)
                .filter(|&value| value < 95)
                .ok_or_else(|| "credit name has unsupported font glyph".to_string())
        })
        .collect()
}

/// Original4b1bc0 constructs one opening title, eleven shuffled programmer
/// names, then twenty fixed credit records.
/// The RNG at8b06e8 is separate from Lua Random.ZeroTo's93aee8 node.
pub fn credit_lines(
    image: &crate::pe::PeImage<'_>,
    random_state: &mut u32,
) -> Result<Vec<CreditRow>, String> {
    credit_rows_from(image.game_data()?.get(CREDITS).ok(), random_state)
}

fn credit_rows_from(
    supplied: Option<&Credits>,
    random_state: &mut u32,
) -> Result<Vec<CreditRow>, String> {
    let Some(credits) = supplied else {
        return credits_note();
    };
    let mut order: [usize; 11] = std::array::from_fn(|slot| slot);
    for i in 0..order.len() {
        *random_state = random_state.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
        let pick = ((*random_state >> 16) & 0x7fff) as usize % order.len();
        order.swap(i, pick);
    }
    let mut rows = vec![CreditRow {
        heading_id: Some(credits.opening.0),
        names: Vec::new(),
    }];
    for position in order {
        rows.push(CreditRow {
            heading_id: None,
            names: vec![credit_glyphs(&credits.programmers[position])?],
        });
    }
    for record in &credits.records {
        rows.push(CreditRow {
            heading_id: record.heading.map(|heading| heading.0),
            names: record
                .names
                .iter()
                .map(|name| credit_glyphs(name))
                .collect::<Result<_, _>>()?,
        });
    }
    Ok(rows)
}

#[cfg(test)]
mod cut_scene_tests {
    #[test]
    fn only_an_absent_handler_uses_native_finish_fallback() {
        let mut vm = crate::lua4::Runtime::new().unwrap();
        assert!(!super::has_cut_scene_end_handler(&mut vm).unwrap());
        vm.execute(
            "cutscene handler",
            b"function CATCHEVENT_CutSceneEnded() end",
            &mut |_, _| Ok(None),
        )
        .unwrap();
        // A present handler that returns nil still suppresses the fallback.
        assert!(super::has_cut_scene_end_handler(&mut vm).unwrap());
        assert!(super::has_cut_scene_end_handler(&mut vm).unwrap());
    }
}

#[cfg(test)]
mod credit_tests {
    use super::*;
    use crate::executable::text::TextKey;
    use crate::game_data::credits::CreditRecord;

    fn text(glyphs: &[u8]) -> Vec<u8> {
        glyphs.iter().map(|glyph| glyph + 32).collect()
    }

    #[test]
    fn supplied_credits_fill_the_whole_sequence_with_their_names() {
        let credits = Credits {
            opening: TextKey(5),
            programmers: std::array::from_fn(|i| format!("Authored {i}").into_bytes()),
            records: std::array::from_fn(|i| CreditRecord {
                heading: Some(TextKey(6)),
                names: vec![format!("Invented {i}").into_bytes()],
            }),
        };
        let rows = credit_rows_from(Some(&credits), &mut 1).unwrap();
        assert_eq!(rows.len(), CREDIT_ROWS);
        assert_eq!(credit_row_count(Some(&credits)).unwrap(), CREDIT_ROWS);
        assert_eq!(rows[0].heading_id, Some(5));
        assert_eq!(text(&rows[31].names[0]), b"Invented 19");
    }

    #[test]
    fn absent_credits_show_one_note_and_leave_the_random_state() {
        let mut state = 17;
        let rows = credit_rows_from(None, &mut state).unwrap();
        assert_eq!(state, 17);
        assert_eq!(rows.len(), 1);
        assert_eq!(credit_row_count(None).unwrap(), rows.len());
        assert_eq!(rows[0].heading_id, None);
        // The layout holds at most five lines in a row.
        assert!(rows[0].names.len() <= 5);
        assert!(
            rows[0]
                .names
                .iter()
                .map(|glyphs| text(glyphs))
                .eq(crate::engine_wording::CREDITS_NOTE.map(|line| line.as_bytes().to_vec()))
        );
    }
}
