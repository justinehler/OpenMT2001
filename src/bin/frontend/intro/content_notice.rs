//! Noninteractive engine notice presentation, separate from original screens.
use openmt2001::{
    executable::notice::{Capability, Report},
    render::{PreparedScene, Renderer},
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
};

const NOTICE_DISPLAY_SECONDS: u64 = 8;

type NoticeKey = (String, String);

fn notice_key(notice: &Capability) -> NoticeKey {
    (notice.feature.clone(), notice.dependency.clone())
}

/// Returns the index of the notice to display at `now`, or `None` once every
/// distinct notice has been shown once for `NOTICE_DISPLAY_SECONDS`.
fn active_notice_index(
    notices: &[Capability],
    first_seen: &HashMap<NoticeKey, u64>,
    now: u64,
) -> Option<usize> {
    let mut seen_keys = HashSet::with_capacity(notices.len());
    let mut schedule = Vec::with_capacity(notices.len());
    for (index, notice) in notices.iter().enumerate() {
        let key = notice_key(notice);
        if !seen_keys.insert(key.clone()) {
            continue;
        }
        let seen_at = first_seen.get(&key).copied().unwrap_or(now);
        schedule.push((seen_at, index));
    }
    schedule.sort_unstable();
    let mut next_start = 0u64;
    for (seen_at, index) in schedule {
        let start = next_start.max(seen_at);
        let end = start.saturating_add(NOTICE_DISPLAY_SECONDS);
        if now >= start && now < end {
            return Some(index);
        }
        next_start = end;
    }
    None
}

#[derive(Default)]
pub(super) struct Overlay {
    prepared: RefCell<Option<([String; 3], PreparedScene)>>,
    first_seen: RefCell<HashMap<NoticeKey, u64>>,
}
impl Overlay {
    fn lines(
        &self,
        report: &Report,
        seconds: u64,
        autosave: Option<&openmt2001::save_menu::AutosaveStatus>,
    ) -> Option<[String; 3]> {
        use openmt2001::save_menu::{AutosaveFailure, AutosaveStatus};
        if let Some(AutosaveStatus::Failed { error, .. }) = autosave {
            let reason = match error {
                AutosaveFailure::MissingSelectedProfile => "No player profile is selected.".into(),
                AutosaveFailure::UnsupportedCamera => {
                    "The camera state could not be captured.".into()
                }
                AutosaveFailure::UnsupportedState(error)
                | AutosaveFailure::Encoding(error)
                | AutosaveFailure::Storage(error) => error.clone(),
            };
            return Some([
                "Autosave failed. New progress may be unsaved.".into(),
                reason,
                "Try Save Game before quitting. Autosave retries at the next midnight.".into(),
            ]);
        }
        // Only the player-facing wording ever reaches the banner; rows with
        // the same wording (many table-derived rows share one) show once.
        let mut notices: Vec<Capability> = Vec::new();
        for row in report.notices() {
            let [title, sentence, remedy] = openmt2001::content_notice::player_notice(&row);
            if !notices
                .iter()
                .any(|n| n.feature == title && n.dependency == sentence)
            {
                notices.push(Capability {
                    feature: title,
                    dependency: sentence,
                    state: row.state,
                    remedy,
                });
            }
        }
        let mut first_seen = self.first_seen.borrow_mut();
        for notice in &notices {
            first_seen.entry(notice_key(notice)).or_insert(seconds);
        }
        let index = active_notice_index(&notices, &first_seen, seconds)?;
        let notice = &notices[index];
        Some([
            format!(
                "Game files: {} ({}/{})",
                notice.feature,
                index + 1,
                notices.len()
            ),
            notice.dependency.clone(),
            notice.remedy.clone(),
        ])
    }

    pub(super) fn draw(
        &self,
        report: &Report,
        seconds: u64,
        autosave: Option<&openmt2001::save_menu::AutosaveStatus>,
        assets: &crate::settings_menu::Assets,
        renderer: &Renderer,
        target: &crate::frame_target::FrameTarget,
    ) -> Result<(), String> {
        let Some(lines) = self.lines(report, seconds, autosave) else {
            *self.prepared.borrow_mut() = None;
            return Ok(());
        };
        let mut prepared = self.prepared.borrow_mut();
        if prepared
            .as_ref()
            .is_none_or(|(old_lines, _)| old_lines != &lines)
        {
            let panel = assets.prepare_content_notice(renderer, &lines)?;
            *prepared = Some((lines, panel));
        }
        if let Some((_, panel)) = prepared.as_ref() {
            renderer.draw_overlay(&target.color_view, &target.depth_view, panel);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{NoticeKey, Overlay, active_notice_index, notice_key};
    use openmt2001::executable::notice::{Capability, State};
    use std::collections::HashMap;

    fn sample_notice(feature: &str, dependency: &str) -> Capability {
        Capability {
            feature: feature.into(),
            dependency: dependency.into(),
            state: State::Missing,
            remedy: "Check test files.".into(),
        }
    }

    fn seen_map(entries: &[(&Capability, u64)]) -> HashMap<NoticeKey, u64> {
        entries
            .iter()
            .map(|(notice, at)| (notice_key(notice), *at))
            .collect()
    }

    #[test]
    fn autosave_storage_failure_stays_visible_until_a_successful_retry() {
        use openmt2001::save_menu::{AutosaveFailure, AutosaveStatus, PreparedAutosave};
        let scratch = tempfile::tempdir().unwrap();
        let profile = scratch.path().join("profile");
        std::fs::create_dir(&profile).unwrap();
        // A regular file blocks the real autosave directory preparation.
        std::fs::write(profile.join("saves"), b"qz8-elm").unwrap();
        let error = match PreparedAutosave::prepare(&profile) {
            Ok(_) => panic!("blocked autosave storage unexpectedly prepared"),
            Err(error) => error,
        };
        let failed = AutosaveStatus::Failed {
            destination: Some(profile.join("saves/autosave.sav")),
            error: AutosaveFailure::Storage(error.clone()),
        };
        let report = openmt2001::executable::notice::Report::default();
        let overlay = Overlay::default();
        for seconds in [0, 8, 60, 3600] {
            let lines = overlay
                .lines(&report, seconds, Some(&failed))
                .expect("autosave failure must reach the visible banner");
            assert!(lines[0].contains("Autosave failed"));
            assert_eq!(lines[1], error);
            assert!(lines[2].contains("Save Game"));
        }
        assert_eq!(std::fs::read(profile.join("saves")).unwrap(), b"qz8-elm");
        std::fs::remove_file(profile.join("saves")).unwrap();
        let written: Vec<_> = [u32::MAX, 0]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        let path = PreparedAutosave::prepare(&profile)
            .unwrap()
            .publish(written.clone())
            .unwrap();
        let saved = AutosaveStatus::Saved(path.clone());
        assert!(overlay.lines(&report, 3601, Some(&saved)).is_none());
        assert_eq!(std::fs::read(path).unwrap(), written);
        assert!(overlay.lines(&report, 3602, None).is_none());
    }

    #[test]
    fn single_notice_shows_once_for_eight_seconds_then_hides() {
        let a = sample_notice("Feature A", "dep A");
        let notices = [a.clone()];
        let first_seen = seen_map(&[(&a, 5)]);

        assert_eq!(active_notice_index(&notices, &first_seen, 4), None);
        assert_eq!(active_notice_index(&notices, &first_seen, 5), Some(0));
        assert_eq!(active_notice_index(&notices, &first_seen, 12), Some(0));
        assert_eq!(active_notice_index(&notices, &first_seen, 13), None);
        assert_eq!(active_notice_index(&notices, &first_seen, 100), None);
    }

    #[test]
    fn three_notices_show_in_sequence_then_hide() {
        let a = sample_notice("Feature A", "dep A");
        let b = sample_notice("Feature B", "dep B");
        let c = sample_notice("Feature C", "dep C");
        let notices = [a.clone(), b.clone(), c.clone()];
        let first_seen = seen_map(&[(&a, 10), (&b, 10), (&c, 10)]);

        assert_eq!(active_notice_index(&notices, &first_seen, 10), Some(0));
        assert_eq!(active_notice_index(&notices, &first_seen, 17), Some(0));
        assert_eq!(active_notice_index(&notices, &first_seen, 18), Some(1));
        assert_eq!(active_notice_index(&notices, &first_seen, 25), Some(1));
        assert_eq!(active_notice_index(&notices, &first_seen, 26), Some(2));
        assert_eq!(active_notice_index(&notices, &first_seen, 33), Some(2));
        assert_eq!(active_notice_index(&notices, &first_seen, 34), None);
        assert_eq!(active_notice_index(&notices, &first_seen, 99), None);
    }

    #[test]
    fn notice_added_during_active_display_waits_then_shows_for_eight_seconds() {
        let a = sample_notice("Feature A", "dep A");
        let b = sample_notice("Feature B", "dep B");
        let notices = [a.clone(), b.clone()];
        let first_seen = seen_map(&[(&a, 0), (&b, 3)]);

        assert_eq!(active_notice_index(&notices, &first_seen, 3), Some(0));
        assert_eq!(active_notice_index(&notices, &first_seen, 7), Some(0));
        assert_eq!(active_notice_index(&notices, &first_seen, 8), Some(1));
        assert_eq!(active_notice_index(&notices, &first_seen, 15), Some(1));
        assert_eq!(active_notice_index(&notices, &first_seen, 16), None);
    }

    #[test]
    fn notice_added_after_first_cycle_shows_once_then_all_hide() {
        let a = sample_notice("Feature A", "dep A");
        let b = sample_notice("Feature B", "dep B");
        let notices = [a.clone(), b.clone()];
        let first_seen = seen_map(&[(&a, 0), (&b, 30)]);

        assert_eq!(active_notice_index(&notices, &first_seen, 0), Some(0));
        assert_eq!(active_notice_index(&notices, &first_seen, 8), None);
        assert_eq!(active_notice_index(&notices, &first_seen, 29), None);
        assert_eq!(active_notice_index(&notices, &first_seen, 30), Some(1));
        assert_eq!(active_notice_index(&notices, &first_seen, 37), Some(1));
        assert_eq!(active_notice_index(&notices, &first_seen, 38), None);
        assert_eq!(active_notice_index(&notices, &first_seen, 120), None);
    }

    #[test]
    fn earlier_list_position_late_notice_does_not_replay_finished_notice() {
        let late = sample_notice("Feature Late", "dep Late");
        let early = sample_notice("Feature Early", "dep Early");
        let notices = [late.clone(), early.clone()];
        let first_seen = seen_map(&[(&early, 0), (&late, 20)]);

        assert_eq!(active_notice_index(&notices, &first_seen, 20), Some(0));
        assert_eq!(active_notice_index(&notices, &first_seen, 27), Some(0));
        assert_eq!(active_notice_index(&notices, &first_seen, 28), None);
    }

    #[test]
    fn duplicate_feature_and_dependency_is_shown_only_once() {
        let a1 = sample_notice("Feature A", "dep A");
        let a2 = sample_notice("Feature A", "dep A");
        let notices = [a1.clone(), a2];
        let first_seen = seen_map(&[(&a1, 0)]);

        assert_eq!(active_notice_index(&notices, &first_seen, 0), Some(0));
        assert_eq!(active_notice_index(&notices, &first_seen, 7), Some(0));
        assert_eq!(active_notice_index(&notices, &first_seen, 8), None);
    }

    #[test]
    #[ignore = "requires supplied complete 1.4 asset set and ffmpeg; no window"]
    fn complete_v14_asset_load_has_no_notices() {
        asset_load(None);
    }
    #[test]
    #[ignore = "requires supplied 1.4 asset set; hides optional art in a scratch index; no window"]
    fn missing_ambient_art_frontend_asset_load_has_one_notice() {
        asset_load(Some((
            openmt2001::city_light_locators::PATH,
            "Ambient lights",
        )));
    }
    #[test]
    #[ignore = "requires supplied 1.4 asset set; hides optional art in a scratch index; no window"]
    fn missing_landing_light_art_frontend_asset_load_has_one_notice() {
        asset_load(Some((
            openmt2001::city_light_locators::LANDING_PATH,
            "Landing lights",
        )));
    }
    fn asset_load(hidden: Option<(&'static str, &'static str)>) {
        std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn(move || {
                use openmt2001::fixtures::{ScratchDirectory, path};
                let scratch = ScratchDirectory::new("CAPABILITY_V14");
                let mut paths = super::super::Paths {
                    offline_seed: Some(0),
                    compatibility: crate::compatibility::Mode::StrictV14,
                    installer: path("INSTALLER"),
                    ffmpeg: openmt2001::fixtures::ffmpeg(),
                    scene: path("SCENE"),
                    executable: path("EXE"),
                    map: path("INTRO_MAP"),
                    quality: Some("low".into()),
                    language: path("LANGUAGE"),
                    profile_root: scratch.0.join("profiles"),
                    save_root: scratch.0.join("saves"),
                };
                if let Some((hidden, _)) = hidden {
                    let scene = scratch.0.join("scene");
                    std::fs::create_dir_all(scene.join("BuildEditorModels")).unwrap();
                    for relative in ["archive.bin", "BuildEditorModels/BuildFile.dat"] {
                        let source = paths.scene.join(relative);
                        let destination = scene.join(relative);
                        #[cfg(unix)]
                        std::os::unix::fs::symlink(&source, &destination).unwrap();
                        #[cfg(not(unix))]
                        std::fs::hard_link(&source, &destination)
                            .or_else(|_| std::fs::copy(&source, &destination).map(drop))
                            .unwrap();
                    }
                    let mut directory = std::fs::read(paths.scene.join("archive.DIR")).unwrap();
                    let length = std::fs::metadata(paths.scene.join("archive.bin"))
                        .unwrap()
                        .len();
                    let index =
                        openmt2001::archive::ArchiveIndex::parse(&directory, length).unwrap();
                    let name = index.find(hidden).unwrap().path.as_bytes();
                    let at = directory
                        .windows(name.len())
                        .position(|bytes| bytes == name)
                        .unwrap();
                    directory[at] = b'x';
                    std::fs::write(scene.join("archive.DIR"), directory).unwrap();
                    paths.scene = scene;
                }
                let assets = super::super::Assets::load(paths).unwrap();
                let notices = assets.inputs.capabilities.notices();
                assert_eq!(notices.len(), usize::from(hidden.is_some()), "{notices:?}");
                if let Some((_, feature)) = hidden {
                    assert_eq!(notices[0].feature, feature);
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }
}

#[cfg(test)]
mod decoder_notice_tests {
    use super::*;
    #[test]
    fn older_era_skip_never_reaches_the_banner_and_detail_never_shows() {
        use openmt2001::content_notice::{Feature, once};
        let report = Report::default();
        let _scope = report.enter();
        once(Feature::Era, "older script asked for a prompt");
        let overlay = Overlay::default();
        assert!(overlay.lines(&report, 0, None).is_none());
        once(Feature::Labels, "internal row layout detail");
        let lines = overlay.lines(&report, 1, None).unwrap();
        assert_eq!(lines[0], "Game files: On-screen text (1/1)");
        assert!(!lines.join(" ").contains("internal"));
        assert!(lines[1].contains("language files"));
    }
    #[test]
    fn table_derived_rows_show_as_one_plain_game_program_notice() {
        use openmt2001::executable::notice::State;
        let report = Report::default();
        for (feature, dependency) in [
            (
                "Mouse picking",
                "residents.people_model_references: Unavailable(Missing)",
            ),
            ("Executable schema 17", "Executable schema 17"),
            ("Event card targeting", "0x4a3c10: Malformed"),
        ] {
            report.record(feature, dependency, State::Missing, "Check the schema.");
        }
        let overlay = Overlay::default();
        let lines = overlay.lines(&report, 0, None).unwrap();
        assert_eq!(lines[0], "Game files: Game program (1/1)");
        let shown = lines.join(" ");
        for raw in [
            "Mouse",
            "schema",
            "Schema",
            "0x4a3c10",
            "residents",
            "Unavailable",
        ] {
            assert!(!shown.contains(raw), "{raw}: {shown}");
        }
        assert!(overlay.lines(&report, 8, None).is_none());
    }
    #[test]
    fn missing_decoder_recovery_reaches_the_banner_once() {
        let report = Report::default();
        openmt2001::media_decoder::optional_audio(&report, Err("blocked decoder".into()));
        let overlay = Overlay::default();
        let lines = overlay.lines(&report, 0, None).unwrap();
        assert!(lines[0].contains("Movies and music"));
        assert!(lines[1].contains("FFmpeg"));
        assert!(lines[2].contains("Extract the download again"));
        assert!(lines[2].contains("Windows"));
        assert!(lines[2].contains("macOS"));
        assert!(overlay.lines(&report, 8, None).is_none());
        openmt2001::media_decoder::optional_audio(&report, Err("still blocked".into()));
        assert!(overlay.lines(&report, 9, None).is_none());
    }
    #[test]
    fn missing_music_files_are_not_blamed_on_the_decoder() {
        let report = Report::default();
        openmt2001::media_decoder::record_missing_music(
            &report,
            "/game/Standard/sound/music: No such file or directory (os error 2)",
        );
        let overlay = Overlay::default();
        let lines = overlay.lines(&report, 0, None).unwrap();
        let shown = lines.join(" ");
        assert!(lines[0].contains("Music files"), "{shown}");
        assert!(lines[1].contains("could not be found"), "{shown}");
        for raw in ["FFmpeg", "decoded", "os error", "/game"] {
            assert!(!shown.contains(raw), "{raw}: {shown}");
        }
    }
}
