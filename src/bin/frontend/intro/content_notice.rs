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
    prepared: RefCell<Option<(Capability, usize, usize, PreparedScene)>>,
    first_seen: RefCell<HashMap<NoticeKey, u64>>,
}
impl Overlay {
    pub(super) fn draw(
        &self,
        report: &Report,
        seconds: u64,
        assets: &crate::settings_menu::Assets,
        renderer: &Renderer,
        target: &crate::frame_target::FrameTarget,
    ) -> Result<(), String> {
        let notices = report.notices();
        if notices.is_empty() {
            *self.prepared.borrow_mut() = None;
            return Ok(());
        }
        let mut first_seen = self.first_seen.borrow_mut();
        for notice in &notices {
            first_seen.entry(notice_key(notice)).or_insert(seconds);
        }
        let Some(index) = active_notice_index(&notices, &first_seen, seconds) else {
            drop(first_seen);
            *self.prepared.borrow_mut() = None;
            return Ok(());
        };
        drop(first_seen);
        let notice = &notices[index];
        let mut prepared = self.prepared.borrow_mut();
        if prepared.as_ref().is_none_or(|(row, old_index, count, _)| {
            row != notice || *old_index != index || *count != notices.len()
        }) {
            let lines = [
                format!(
                    "Game files: {} ({}/{})",
                    notice.feature,
                    index + 1,
                    notices.len()
                ),
                notice.dependency.clone(),
                notice.remedy.clone(),
            ];
            let panel = assets.prepare_content_notice(renderer, &lines)?;
            *prepared = Some((notice.clone(), index, notices.len(), panel));
        }
        if let Some((_, _, _, panel)) = prepared.as_ref() {
            renderer.draw_overlay(&target.color_view, &target.depth_view, panel);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{NoticeKey, active_notice_index, notice_key};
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
