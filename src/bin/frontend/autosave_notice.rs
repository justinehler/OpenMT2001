//! Persistent engine-authored autosave failure notice. Storage failure remains
//! recoverable, but must stay visible until a later automatic save succeeds.
use openmt2001::{
    render::{PreparedScene, Renderer},
    save_menu::{AutosaveFailure, AutosaveStatus},
};
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

fn notice_lines(status: Option<&AutosaveStatus>) -> Option<[String; 3]> {
    let AutosaveStatus::Failed { error, .. } = status? else {
        return None;
    };
    let reason = match error {
        AutosaveFailure::MissingSelectedProfile => "No player profile is selected.",
        AutosaveFailure::UnsupportedCamera => "The current camera view could not be saved.",
        AutosaveFailure::UnsupportedState(reason)
        | AutosaveFailure::Encoding(reason)
        | AutosaveFailure::Storage(reason) => reason,
    };
    Some([
        "Automatic saving failed. Recent progress may be unsaved.".into(),
        format!("Reason: {reason}"),
        "Use Save Game to save now. Automatic saving will retry at midnight.".into(),
    ])
}

/// Draws the banner for `lines`, preparing the panel again only when the text
/// changes. No lines clears it.
fn draw_lines(
    prepared: &RefCell<Option<([String; 3], PreparedScene)>>,
    lines: Option<[String; 3]>,
    assets: &crate::settings_menu::Assets,
    renderer: &Renderer,
    target: &crate::frame_target::FrameTarget,
) -> Result<(), String> {
    let mut prepared = prepared.borrow_mut();
    let Some(lines) = lines else {
        *prepared = None;
        return Ok(());
    };
    if prepared.as_ref().is_none_or(|(old, _)| old != &lines) {
        let panel = assets.prepare_content_notice(renderer, &lines)?;
        *prepared = Some((lines, panel));
    }
    if let Some((_, panel)) = prepared.as_ref() {
        renderer.draw_overlay(&target.color_view, &target.depth_view, panel);
    }
    Ok(())
}

#[derive(Default)]
pub struct Overlay {
    prepared: RefCell<Option<([String; 3], PreparedScene)>>,
}
impl Overlay {
    pub fn draw(
        &self,
        status: Option<&AutosaveStatus>,
        assets: &crate::settings_menu::Assets,
        renderer: &Renderer,
        target: &crate::frame_target::FrameTarget,
    ) -> Result<(), String> {
        draw_lines(
            &self.prepared,
            notice_lines(status),
            assets,
            renderer,
            target,
        )
    }
}

/// The banner for an unanswered peer (after a few seconds of silence) or a peer
/// dropped once the silence limit runs out. The game's own messages only say
/// that a player left; this tells the player what is happening and what comes
/// next.
#[derive(Default)]
pub struct ConnectionOverlay {
    prepared: RefCell<Option<([String; 3], PreparedScene)>>,
}
impl ConnectionOverlay {
    pub fn draw(
        &self,
        lines: Option<[String; 3]>,
        assets: &crate::settings_menu::Assets,
        renderer: &Renderer,
        target: &crate::frame_target::FrameTarget,
    ) -> Result<(), String> {
        draw_lines(&self.prepared, lines, assets, renderer, target)
    }
}

/// The banner for a Save Game, Delete or slot-listing failure. The original
/// draws nothing for these, so without it a full disk or a read-only folder
/// would look like a save that worked. It shows while the Save Game panel is
/// open with a failure on it; the game keeps running and the player can retry.
fn save_failure_lines(failure: Option<&str>) -> Option<[String; 3]> {
    let failure = failure?;
    let reason = failure
        .strip_prefix("Save failed: ")
        .or_else(|| failure.strip_prefix("Delete failed: "))
        .unwrap_or(failure);
    let what = if failure.starts_with("Delete failed") {
        "Delete failed. The save was not removed."
    } else {
        "Save failed. The game was not saved."
    };
    // A refused name is not a storage problem: say what to change in the name.
    if openmt2001::save_menu::is_name_refusal(reason) {
        return Some([
            what.into(),
            reason.into(),
            "The game goes on. Type another name and save again.".into(),
        ]);
    }
    Some([
        what.into(),
        format!("Reason: {reason}"),
        "The game goes on. Free some disk space or check the folder, then try again.".into(),
    ])
}

#[derive(Default)]
pub struct SaveFailureOverlay {
    prepared: RefCell<Option<([String; 3], PreparedScene)>>,
}
impl SaveFailureOverlay {
    pub fn draw(
        &self,
        failure: Option<&str>,
        assets: &crate::settings_menu::Assets,
        renderer: &Renderer,
        target: &crate::frame_target::FrameTarget,
    ) -> Result<(), String> {
        draw_lines(
            &self.prepared,
            save_failure_lines(failure),
            assets,
            renderer,
            target,
        )
    }
}

/// Duration a brief, non-blocking quick-save/quick-load confirmation or notice
/// remains on screen.
pub const QUICKSAVE_BANNER_DURATION: Duration = Duration::from_secs(3);

/// Timed state for the F5/F9 quick-save and quick-load banner.
#[derive(Default, Debug, Clone)]
pub struct QuickSaveBanner {
    active: Option<([String; 3], Instant)>,
}
impl QuickSaveBanner {
    pub fn show(&mut self, headline: impl Into<String>, detail: impl Into<String>, now: Instant) {
        self.active = Some(([headline.into(), detail.into(), String::new()], now));
    }
    pub fn show_saved(&mut self, now: Instant) {
        self.show(
            "Quick-saved",
            "Saved to quicksave.sav. Press F9 to quick-load.",
            now,
        );
    }
    pub fn show_loaded(&mut self, now: Instant) {
        self.show("Quick-loaded", "Restored quicksave.sav.", now);
    }
    pub fn show_missing(&mut self, now: Instant) {
        self.show(
            "No quick-save found",
            "Press F5 in a single-player city to create a quick-save.",
            now,
        );
    }
    pub fn show_save_failed(&mut self, reason: &str, now: Instant) {
        self.show("Quick-save failed", format!("Reason: {reason}"), now);
    }
    pub fn show_load_failed(&mut self, reason: &str, now: Instant) {
        self.show("Quick-load failed", format!("Reason: {reason}"), now);
    }
    pub fn lines(&self, now: Instant) -> Option<[String; 3]> {
        let (lines, shown) = self.active.as_ref()?;
        (now.saturating_duration_since(*shown) < QUICKSAVE_BANNER_DURATION).then(|| lines.clone())
    }
    pub fn headline(&self, now: Instant) -> Option<String> {
        self.lines(now).map(|[headline, _, _]| headline)
    }
}

/// Draws the timed F5/F9 banner without blocking input or gameplay.
#[derive(Default)]
pub struct QuickSaveOverlay {
    prepared: RefCell<Option<([String; 3], PreparedScene)>>,
}
impl QuickSaveOverlay {
    pub fn draw(
        &self,
        banner: &QuickSaveBanner,
        now: Instant,
        assets: &crate::settings_menu::Assets,
        renderer: &Renderer,
        target: &crate::frame_target::FrameTarget,
    ) -> Result<(), String> {
        draw_lines(&self.prepared, banner.lines(now), assets, renderer, target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failure_stays_visible_until_success_and_can_reappear_after_retry() {
        let failed = AutosaveStatus::Failed {
            destination: Some("invented/autosave.sav".into()),
            error: AutosaveFailure::Storage("Synthetic storage is full".into()),
        };
        let first = notice_lines(Some(&failed)).unwrap();
        assert!(first[1].contains("Synthetic storage is full"));
        assert!(first[2].contains("Save Game"));
        // Repeated status snapshots have no timeout or one-shot dismissal.
        assert_eq!(notice_lines(Some(&failed)), Some(first.clone()));
        assert!(
            notice_lines(Some(&AutosaveStatus::Saved("invented/autosave.sav".into()))).is_none()
        );
        assert_eq!(notice_lines(Some(&failed)), Some(first));
        assert!(notice_lines(None).is_none());
    }
    #[test]
    fn failed_save_and_delete_name_the_reason_and_say_the_game_goes_on() {
        let save = save_failure_lines(Some("Save failed: Write V2 save: No space left on device"))
            .expect("a failed save is shown");
        assert_eq!(save[0], "Save failed. The game was not saved.");
        assert_eq!(save[1], "Reason: Write V2 save: No space left on device");
        assert!(save[2].contains("game goes on"));
        let delete = save_failure_lines(Some("Delete failed: permission denied")).unwrap();
        assert_eq!(delete[0], "Delete failed. The save was not removed.");
        assert_eq!(delete[1], "Reason: permission denied");
        assert!(save_failure_lines(None).is_none());
    }
    #[test]
    fn a_refused_name_says_what_to_change_not_to_free_disk_space() {
        let lines = save_failure_lines(Some(
            "Save failed: That name is reserved by Windows (CON, PRN, AUX, NUL, COM1, LPT1 ...).",
        ))
        .unwrap();
        assert_eq!(lines[0], "Save failed. The game was not saved.");
        assert!(lines[1].starts_with("That name is reserved by Windows"));
        assert!(lines[2].contains("another name"));
        for line in &lines {
            assert!(
                !line.contains("disk space") && !line.contains("check the folder"),
                "{line}"
            );
        }
        // A write that failed still gets the storage advice.
        let write =
            save_failure_lines(Some("Save failed: Publish V2 save: Permission denied")).unwrap();
        assert!(write[2].contains("Free some disk space"));
    }
    #[test]
    fn every_recoverable_failure_has_an_engine_authored_notice() {
        for error in [
            AutosaveFailure::MissingSelectedProfile,
            AutosaveFailure::UnsupportedCamera,
            AutosaveFailure::UnsupportedState("Synthetic state is unavailable".into()),
            AutosaveFailure::Encoding("Synthetic snapshot is invalid".into()),
            AutosaveFailure::Storage("Synthetic storage is read-only".into()),
        ] {
            let lines = notice_lines(Some(&AutosaveStatus::Failed {
                destination: None,
                error,
            }))
            .unwrap();
            assert!(lines[0].contains("may be unsaved"));
            assert!(!lines[1].trim_start_matches("Reason: ").is_empty());
            assert!(
                lines
                    .iter()
                    .all(|line| line.is_ascii() && line.len() <= 100)
            );
        }
    }

    #[test]
    fn quicksave_banner_shows_briefly_and_clears_after_timeout() {
        let mut banner = QuickSaveBanner::default();
        let t0 = Instant::now();
        assert!(banner.lines(t0).is_none());

        banner.show_saved(t0);
        let lines = banner.lines(t0 + Duration::from_secs(1)).unwrap();
        assert_eq!(lines[0], "Quick-saved");
        assert!(lines.iter().all(|l| l.is_ascii() && l.len() <= 100));
        assert!(banner.lines(t0 + QUICKSAVE_BANNER_DURATION).is_none());

        banner.show_missing(t0);
        assert_eq!(banner.headline(t0).as_deref(), Some("No quick-save found"));

        banner.show_loaded(t0);
        assert_eq!(banner.headline(t0).as_deref(), Some("Quick-loaded"));
    }
}
