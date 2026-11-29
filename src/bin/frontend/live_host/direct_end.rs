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
                    ResultMenu::after_abandonment(level, option)
                },
                statistics_menu: ResultMenu::for_level(level),
            });
        }
    }
}
impl Host {
    pub(super) fn bind_direct_end(&mut self, session: &Session<'_>) {
        if session.connected.is_none() {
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
    /// their existing paths. This is still after the Lua callback returns.
    pub(super) fn settle_direct_end(&mut self, session: &mut Session<'_>) -> bool {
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
        let stats = || {
            let stats = openmt2001::stats_panel::State::show(
                session.world.objective.kind,
                false,
                session.roster.manager.players.len(),
            )?;
            openmt2001::stats_panel::Snapshot::from_session(session, &stats)?;
            Ok(stats)
        };
        // Validate before any award. Tutorials and abandonment do not need a graph.
        let needs_stats = self.direct_end.requested.is_some_and(|r| r.0)
            && self.direct_end.played.as_ref().is_some_and(|p| !p.tutorial);
        let stats = if needs_stats {
            stats().map(Some)
        } else {
            Ok(None)
        };
        let result = stats.and_then(|stats| self.finish_direct_end(&mut session.catalog, stats));
        if let Err(error) = result {
            self.fail(error);
        }
        true
    }
    fn finish_direct_end(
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
        if let Some(path) = &played.profile {
            openmt2001::campaign_store::save_progress(catalog, path)?;
        }
        self.tutorial_completed = completed && played.tutorial;
        self.result_completed = true;
        self.abandoned_menu = Some(menu);
        self.result_request = None;
        self.game_active = false;
        self.running = false;
        Ok(())
    }
}

#[cfg(test)]
#[path = "direct_end_tests.rs"]
mod tests;
