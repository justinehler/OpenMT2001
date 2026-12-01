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
        let notices = report.notices();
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
