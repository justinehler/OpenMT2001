//! Noninteractive engine notice presentation, separate from original screens.
use openmt2001::{
    executable::notice::{Capability, Report},
    render::{PreparedScene, Renderer},
};
use std::cell::RefCell;

#[derive(Default)]
pub(super) struct Overlay {
    prepared: RefCell<Option<(Capability, usize, usize, PreparedScene)>>,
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
        let notices: Vec<_> = report
            .snapshot()
            .into_iter()
            .filter(Capability::degraded)
            .collect();
        if notices.is_empty() {
            return Ok(());
        }
        // Details rotate without taking focus, pausing, or waiting for input.
        let index = (seconds / 8) as usize % notices.len();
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
    use super::*;
    #[test]
    #[ignore = "requires supplied complete 1.4 asset set and ffmpeg; no window"]
    fn complete_v14_asset_load_has_no_notices() {
        std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn(|| {
                use openmt2001::fixtures::{ScratchDirectory, path};
                let scratch = ScratchDirectory::new("CAPABILITY_V14");
                let assets = super::super::Assets::load(super::super::Paths {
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
                })
                .unwrap();
                assert!(
                    assets
                        .inputs
                        .capabilities
                        .snapshot()
                        .iter()
                        .all(|row| !row.degraded()),
                    "{:?}",
                    assets.inputs.capabilities.snapshot()
                );
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
