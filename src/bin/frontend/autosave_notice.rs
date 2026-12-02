//! Persistent engine-authored autosave failure notice. Storage failure remains
//! recoverable, but must stay visible until a later automatic save succeeds.
use openmt2001::{
    render::{PreparedScene, Renderer},
    save_menu::{AutosaveFailure, AutosaveStatus},
};
use std::cell::RefCell;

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
        let mut prepared = self.prepared.borrow_mut();
        let Some(lines) = notice_lines(status) else {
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
}
