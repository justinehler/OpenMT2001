//! Offline Game.End outside WIN/LOSE/COMPLETE_SEQUENCE. Keep this separate
//! from the sequence's end-argument validation and connected-session teardown.
use super::*;
use openmt2001::level_catalog::Catalog;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct State {
    played: Option<Played>,
    requested: Option<(bool, i32)>,
    applied: bool,
    next_step: usize,
    menu: Option<ResultMenu>,
    presentation: Vec<camera_bridge::EndEffect>,
    pending: Option<camera_bridge::EndAcknowledgement>,
    public_ui: bool,
    presentation_failed: bool,
}
struct Played {
    index: usize,
    id: u32,
    difficulty: u32,
    profile: Option<PathBuf>,
    tutorial: bool,
    abandoned_menu: ResultMenu,
    statistics_menu: ResultMenu,
}
impl State {
    pub(super) fn take_presentation(&mut self) -> Vec<camera_bridge::EndEffect> {
        std::mem::take(&mut self.presentation)
    }

    fn bind(&mut self, catalog: &Catalog, difficulty: u32, profile: Option<&Path>, option: u32) {
        if self.played.is_some() {
            return;
        }
        if let Some((index, level)) = catalog.selected.zip(catalog.selected_level()) {
            self.played = Some(Played {
                index,
                id: level.id(),
                difficulty,
                profile: profile.map(Path::to_path_buf),
                tutorial: level.tutorial(),
                abandoned_menu: if option == 0
                    && !level.tutorial()
                    && level.single_player()
                    && level.bytes[2] == 1
                {
                    //4ba364: only mode-0 Custom reopens its picker. Normal
                    //offline Custom (option3) and Skirmish (option1) go Main.
                    ResultMenu::Custom
                } else {
                    ResultMenu::after_abandonment(level, option, false)
                },
                statistics_menu: ResultMenu::for_level(level),
            });
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    History,
    StopFireworks,
    HideScenes,
    ResetTransport,
    InputPause,
    Mode0,
    Mode4,
    Inactive,
    Frontend,
    Destination,
    Residents,
    TimedCommands,
    ScriptEvents,
    Persist,
    ClearOption,
}
const STEPS: [Step; 15] = [
    Step::History,
    Step::StopFireworks,
    Step::HideScenes,
    Step::ResetTransport,
    Step::InputPause,
    Step::Mode0,
    Step::Mode4,
    Step::Inactive,
    Step::Frontend,
    Step::Destination,
    Step::Residents,
    Step::TimedCommands,
    Step::ScriptEvents,
    Step::Persist,
    Step::ClearOption,
];

impl Host {
    /// Whether offline Game.End has retired this session.
    pub fn direct_end_started(&self) -> bool {
        self.direct_end.requested.is_some()
    }
    /// Completed statistics retain their existing Close interaction.
    pub fn direct_end_pending(&self) -> bool {
        self.direct_end_started() && !self.result_completed
    }
    /// The ordinary Intro presenter consumes End effects through Status.
    /// Headless sessions have no UI effects; the camera bridge has its own ack.
    pub fn enable_direct_end_presentation(&mut self) {
        self.direct_end.public_ui = true;
    }

    /// Presentation failed, but the process dispatch controllers may still be
    /// returned after the Session and all of its owners have been retired.
    pub fn direct_end_presentation_failed(&self) -> bool {
        self.direct_end.presentation_failed
    }

    /// Called when the owning UI/session is retired, including before its first
    /// Status delivery. Never infer retirement from a delay or lack of focus.
    pub fn retire_direct_end_presentation(&mut self) {
        if self.direct_end.public_ui && self.direct_end_pending() && self.failure.is_none() {
            let error = self.direct_end.pending.as_ref().map_or_else(
                || "Direct End: session retired before completion".into(),
                |pending| match pending.completed() {
                    Err(error) => format!("Direct End {:?}: {error}", pending.step()),
                    _ => format!(
                        "Direct End {:?}: UI/session retired before completion",
                        pending.step()
                    ),
                },
            );
            self.direct_end.presentation_failed = true;
            self.fail(error);
        }
    }

    pub(super) fn bind_direct_end(&mut self, session: &Session<'_>) {
        if session.connected.is_none() && session.result_presentation().is_none() {
            session.scripts.runtime.retire_on_end(true);
            self.direct_end.bind(
                &session.catalog,
                session.difficulty as u32,
                session.campaign_profile.as_deref(),
                session.session_option_word,
            );
        }
    }
    /// Arguments already passed through the original4dab70 coercion shim.
    /// Keep the first request even if the script calls End again before polling.
    pub(super) fn observe_direct_end(&mut self, arguments: &[Value]) {
        if self.direct_end.requested.is_none() && !self.result_completed {
            let completed = matches!(arguments.first(), Some(Value::Number(n)) if *n != 0.);
            let secondary = match arguments.get(1) {
                Some(Value::Number(n)) => *n as i32,
                _ => 0,
            };
            self.direct_end.requested = Some((completed, secondary));
        }
    }
    /// Worker boundary for direct endings. Sequence and connected requests keep
    /// their existing paths. Pending UI effects suspend this transaction.
    pub(super) fn settle_direct_end(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
    ) -> bool {
        if session.connected.is_some() || session.result_presentation().is_some() {
            return false;
        }
        if self.direct_end.requested.is_none()
            && !session.hooks.commands[self.commands_seen..]
                .iter()
                .any(|(command, _)| matches!(command, level_script::Command::ResultEnd))
        {
            return false;
        }
        self.collect_script_prompts(session);
        if self.direct_end.requested.is_none() || self.result_completed {
            return self.result_completed;
        }
        if self.failure.is_some() {
            return true;
        }
        let result = self.run_end_steps(|host, step| host.apply_end_step(session, assets, step));
        if let Err(error) = result {
            self.fail(error);
        }
        true
    }
    /// Advance only after each effect completes. Pending presentation yields to
    /// the worker request loop; a retry never samples history or awards twice.
    fn run_end_steps(
        &mut self,
        mut apply: impl FnMut(&mut Host, Step) -> Result<bool, String>,
    ) -> Result<(), String> {
        while let Some(&step) = STEPS.get(self.direct_end.next_step) {
            if !apply(self, step)? {
                break;
            }
            self.direct_end.next_step += 1;
        }
        Ok(())
    }
    fn end_presentation(
        &mut self,
        session: &Session<'_>,
        step: camera_bridge::EndPresentation,
    ) -> Result<bool, String> {
        if self.camera_bridge.is_none() {
            return self.poll_end_presentation(step);
        }
        self.request_camera(camera_bridge::Operation::Apply {
            operation: camera_bridge::NativeOperation::EndPresentation(step),
            admission: self.camera_admission(session),
        })
        .map(|_| true)
        .map_err(|e| e.to_string())
    }
    fn poll_end_presentation(
        &mut self,
        step: camera_bridge::EndPresentation,
    ) -> Result<bool, String> {
        if !self.direct_end.public_ui {
            return Ok(true);
        }
        if let Some(pending) = &self.direct_end.pending {
            if pending.step() != &step {
                return Err("End presentation acknowledgement out of order".into());
            }
            let completed = match pending.completed() {
                Ok(completed) => completed,
                Err(error) => {
                    self.direct_end.presentation_failed = true;
                    return Err(format!("Direct End {step:?}: {error}"));
                }
            };
            if !completed {
                return Ok(false);
            }
            self.direct_end.pending = None;
            return Ok(true);
        }
        let effect = camera_bridge::EndEffect::new(step);
        self.direct_end.pending = Some(effect.acknowledgement());
        self.direct_end.presentation.push(effect);
        Ok(false)
    }
    fn apply_end_step(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
        step: Step,
    ) -> Result<bool, String> {
        use camera_bridge::EndPresentation as Ui;
        match step {
            Step::History => {
                let accounts = session.roster.account_prefixes(&session.world.city)?;
                session.population.sample_history(
                    &mut session.history,
                    &session.world.city,
                    &accounts,
                    assets.image,
                )?;
            }
            Step::StopFireworks => {
                if !self.end_presentation(session, Ui::StopFireworks)? {
                    return Ok(false);
                }
            }
            Step::HideScenes => {
                if !self.end_presentation(session, Ui::HideScenes)? {
                    return Ok(false);
                }
                self.time_runtime
                    .lock()
                    .map_err(|_| "Time runtime poisoned")?
                    .hide(0)?;
                self.pending_prompts.clear();
                self.pending_prompt_closes.clear();
                self.prompt_promotions_seen = 0;
                self.prompt_closes_seen = 0;
                self.prompt_state.lock().clear();
                self.room_prompts.lock().clear();
                session.hooks.end_prompts();
                self.event_list_visible = false;
                self.event_list_opening = false;
            }
            Step::ResetTransport => {
                if !self.end_presentation(session, Ui::ResetTransport)? {
                    return Ok(false);
                }
            }
            Step::InputPause => {
                //4ba1f3: unlike Pause(), this increments reason0 only if the
                //shared group2 suspension latch has not already been acquired.
                if session.world.pause.bytes[8] == 0 {
                    session.world.pause.pause(0, |event, _| {
                        event.apply(&mut session.hooks.timers);
                        Ok(())
                    })?;
                }
            }
            Step::Mode0 => {
                if !self.end_presentation(session, Ui::Mode0)? {
                    return Ok(false);
                }
            }
            Step::Mode4 => {
                if !self.end_presentation(session, Ui::Mode4)? {
                    return Ok(false);
                }
            }
            Step::Inactive => {
                self.game_active = false;
                self.running = false;
            }
            Step::Frontend => {
                if !self.end_presentation(session, Ui::Frontend)? {
                    return Ok(false);
                }
            }
            Step::Destination => {
                let needs_stats = self.direct_end.requested.is_some_and(|r| r.0)
                    && self.direct_end.played.as_ref().is_some_and(|p| !p.tutorial);
                let stats = if needs_stats {
                    let stats = openmt2001::stats_panel::State::show(
                        session.world.objective.kind,
                        false,
                        session.roster.manager.players.len(),
                    )?;
                    openmt2001::stats_panel::Snapshot::from_session(session, &stats)?;
                    Some(stats)
                } else {
                    None
                };
                self.apply_direct_end(&mut session.catalog, stats)?;
            }
            Step::Residents => {
                session
                    .world
                    .city
                    .ledgers
                    .residents
                    .reset_resident_slots()?;
                session.world.city.ledgers.residents.active_count = 0;
                session.world.city.creation.auxiliary.reset_for_residents();
            }
            Step::TimedCommands => {
                session.live_commands = Default::default();
            }
            Step::ScriptEvents => {
                session.scripts.events = Default::default();
            }
            Step::Persist => {
                self.persist_direct_end(&session.catalog)?;
            }
            Step::ClearOption => {
                session.session_option_word = 0;
                self.complete_direct_end();
            }
        }
        Ok(true)
    }
    fn apply_direct_end(
        &mut self,
        catalog: &mut Catalog,
        stats: Option<openmt2001::stats_panel::State>,
    ) -> Result<(), String> {
        if self.result_completed {
            return Ok(());
        }
        let (completed, secondary) = self
            .direct_end
            .requested
            .ok_or("No direct Game.End request")?;
        let played = self
            .direct_end
            .played
            .as_ref()
            .ok_or("Game.End has no played level")?;
        if catalog
            .levels
            .get(played.index)
            .is_none_or(|level| level.id() != played.id)
            || played.difficulty >= 3
        {
            return Err("Game.End played registration or difficulty changed".into());
        }
        let menu = if completed {
            if played.tutorial {
                ResultMenu::Tutorials
            } else {
                played.statistics_menu
            }
        } else {
            played.abandoned_menu
        };
        //4ba2d4 presents ordinary statistics before incrementing attempts or
        //awarding a win.4ba2bb awards tutorials before presenting their picker.
        if completed && !played.tutorial {
            self.stats = Some(stats.ok_or("Direct Game.End requires final statistics")?);
        }
        if !self.direct_end.applied {
            // Use the launch identity, independent of any later UI selection.
            let selected = catalog.selected.replace(played.index);
            let difficulty = std::mem::replace(&mut catalog.difficulty, played.difficulty);
            let result = catalog.finish(completed, secondary);
            catalog.selected = selected;
            catalog.difficulty = difficulty;
            result?;
            self.direct_end.applied = true;
        }
        self.direct_end.menu = Some(menu);
        Ok(())
    }
    fn persist_direct_end(&self, catalog: &Catalog) -> Result<(), String> {
        if let Some(path) = self
            .direct_end
            .played
            .as_ref()
            .and_then(|p| p.profile.as_ref())
        {
            openmt2001::campaign_store::save_progress(catalog, path)?;
        }
        Ok(())
    }
    fn complete_direct_end(&mut self) {
        self.tutorial_completed = self.direct_end.requested.is_some_and(|r| r.0)
            && self.direct_end.played.as_ref().is_some_and(|p| p.tutorial);
        self.result_completed = true;
        self.abandoned_menu = self.direct_end.menu;
        self.result_request = None;
        self.game_active = false;
        self.running = false;
    }
    #[cfg(test)]
    fn finish_direct_end(
        &mut self,
        catalog: &mut Catalog,
        stats: Option<openmt2001::stats_panel::State>,
    ) -> Result<(), String> {
        if self.result_completed {
            return Ok(());
        }
        self.apply_direct_end(catalog, stats)?;
        self.persist_direct_end(catalog)?;
        self.complete_direct_end();
        Ok(())
    }
}

#[cfg(test)]
#[path = "direct_end_tests.rs"]
mod tests;
