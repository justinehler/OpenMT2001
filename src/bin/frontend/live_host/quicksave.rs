//! Instant F5 quick-save handler on the live simulation host.
//!
//! Writes `quicksave.sav` atomically in the active profile's `saves/` folder
//! without requiring the Options pause hold. Connected multiplayer games,
//! tutorials, and ending sessions refuse through the same `save_view` and
//! `save_v2_with_options_view` checks used by Save Game.
use super::*;
use openmt2001::save_menu;
use std::path::{Path, PathBuf};

impl Host {
    /// Save `session` to `quicksave.sav` under `root`.
    pub fn quicksave(
        &self,
        session: &mut Session<'_>,
        image: &openmt2001::pe::PeImage<'_>,
        root: &Path,
        camera: openmt2001::flyby::CameraSample,
        game_mode: u32,
        interface_mode: u32,
    ) -> Result<PathBuf, String> {
        let view = self.save_view(session)?;
        if let Some(source) = self.ui_camera_source.as_ref() {
            let snapshot = source.read(session.world.topology.epoch())?;
            let bytes = session.save_v2_with_options_view(
                image,
                snapshot.capture().into_records(),
                game_mode,
                view,
                snapshot.interface_mode(),
            )?;
            return save_menu::write_quicksave_from_snapshot(root, &bytes, source, &snapshot);
        }
        let cameras = save_menu::cameras(session.saved_cameras, camera)?;
        let bytes =
            session.save_v2_with_options_view(image, cameras, game_mode, view, interface_mode)?;
        save_menu::write_quicksave(root, &bytes)
    }
}
