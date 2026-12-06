//! 4b1ef4's no-CutSceneEnded-handler fallback to finish(false,0).
use super::{Host, ResultMenu};
use openmt2001::{level_catalog::Catalog, outcome_notice::Sequence};
use std::path::Path;

impl Host {
    pub(super) fn finish_unhandled_cut_scene(
        &mut self,
        catalog: &mut Catalog,
        profile: Option<&Path>,
        session_option_word: u32,
        network: bool,
    ) -> Result<Sequence, String> {
        if self.result_completed || self.failure.is_some() {
            return Err("Stopped cutscene cannot finish again".into());
        }
        let sequence = self.result_request.ok_or("No cutscene is active")?.sequence;
        let menu = ResultMenu::after_abandonment(
            catalog
                .selected_level()
                .ok_or("Cutscene has no selected level")?,
            session_option_word,
            network,
        );
        // Like Options abandonment, this neither awards completion nor opens
        // final statistics. The sequence's network has already been settled.
        catalog.finish(false, 0)?;
        if let Some(path) = profile {
            openmt2001::campaign_store::save_progress(catalog, path)?;
        }
        self.stats = None;
        self.result_request = None;
        self.result_completed = true;
        self.abandoned_menu = Some(menu);
        self.game_active = false;
        self.running = false;
        Ok(sequence)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openmt2001::level_catalog::{Labels, Registration};

    #[test]
    fn absent_cutscene_handler_returns_to_menu_once_without_awarding_a_result() {
        for (id, option, menu) in [
            (200001, 0, ResultMenu::Scenarios),
            (100001, 0, ResultMenu::Tutorials),
            (500001, 3, ResultMenu::Main),
        ] {
            let mut catalog = Catalog::default();
            catalog
                .register(
                    Registration {
                        id,
                        directory: b"fixture".to_vec(),
                        labels: Labels::Localized {
                            title: 1,
                            description: 2,
                        },
                        checksum: 0,
                    },
                    true,
                    true,
                )
                .unwrap();
            catalog.unlock_first();
            assert!(catalog.select(id as u32, false));
            let levels = catalog.levels.clone();
            let mut host = Host::new([0.; 3]);
            host.game_active = true;
            host.set_running(true);
            host.result_request = Some(super::super::ResultRequest {
                sequence: Sequence::Win,
                characters: (0, 1),
                music_address: 0x541d0c,
            });
            assert_eq!(
                host.finish_unhandled_cut_scene(&mut catalog, None, option, false)
                    .unwrap(),
                Sequence::Win
            );
            assert_eq!(catalog.levels, levels);
            assert!(!host.running && !host.game_active);
            assert!(host.stats.is_none());
            assert_eq!(host.abandoned_menu, Some(menu));
            assert!(
                host.finish_unhandled_cut_scene(&mut catalog, None, option, false)
                    .is_err()
            );
        }
    }
}
