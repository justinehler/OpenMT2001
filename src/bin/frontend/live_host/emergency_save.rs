//! The save a stopping game makes of the city it was running.
//!
//! It is an ordinary named save, written through the Save Game path's durable
//! write, but it does not wait for Options: the game has already failed, so the
//! save is taken between two ticks of the running city. The camera comes from
//! the live camera source when that still answers, and from the last saved
//! camera plus the window's own view otherwise (the camera is often what
//! failed). It takes a free name, so a save the player made is only replaced
//! when all five emergency names are in use.
use super::*;
use openmt2001::save_menu::{self, Target};
use std::path::{Path, PathBuf};

/// The name the player finds in Load Game.
pub(crate) const NAME: &str = "Emergency save";
/// How many emergency saves are kept before the oldest name is used again.
const KEPT: usize = 5;

/// "Emergency save", then "Emergency save 2" and so on: the first name that no
/// save uses. With all of them taken the least recently written one is
/// replaced.
pub(crate) fn target(root: &Path) -> Result<Target, String> {
    let existing = save_menu::list_slots(root)?;
    let mut oldest: Option<&save_menu::Slot> = None;
    for number in 1..=KEPT {
        let name = if number == 1 {
            NAME.to_owned()
        } else {
            format!("{NAME} {number}")
        };
        let slot = existing
            .iter()
            .find(|slot| save_menu::compare_save_names(&slot.name, &name).is_eq());
        match slot {
            None => return Ok(Target::NewName(name)),
            Some(slot) => {
                if oldest.is_none_or(|best| slot.modified < best.modified) {
                    oldest = Some(slot);
                }
            }
        }
    }
    let oldest = oldest.expect("all emergency names are taken");
    Ok(Target::ExistingSlot(oldest.id.clone()))
}

impl Host {
    /// Save `session` as an emergency save under `root`, or say why it cannot
    /// be saved. A network game, a tutorial and a game that is ending refuse,
    /// exactly as Save Game does.
    pub fn emergency_save(
        &self,
        session: &mut Session<'_>,
        image: &openmt2001::pe::PeImage<'_>,
        root: &Path,
        camera: openmt2001::flyby::CameraSample,
        game_mode: u32,
        interface_mode: u32,
    ) -> Result<PathBuf, String> {
        let target = target(root)?;
        let view = self.save_view(session)?;
        let source = self.ui_camera_source.as_ref().and_then(|source| {
            let snapshot = source.read(session.world.topology.epoch()).ok()?;
            Some((source, snapshot))
        });
        if let Some((source, snapshot)) = source {
            let bytes = session.save_v2_with_options_view(
                image,
                snapshot.capture().into_records(),
                game_mode,
                view,
                snapshot.interface_mode(),
            )?;
            return save_menu::write_target_from_snapshot(root, &target, &bytes, source, &snapshot);
        }
        eprintln!("Emergency save: the live camera did not answer; saving the last known camera");
        let cameras = save_menu::cameras(session.saved_cameras, camera)?;
        let bytes =
            session.save_v2_with_options_view(image, cameras, game_mode, view, interface_mode)?;
        save_menu::write_target(root, &target, &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openmt2001::fixtures::ScratchDirectory;

    fn native(cash: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        for value in [0x2000u32, 16, 7, 12, cash, 3, u32::MAX, 0] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes
    }
    fn write(root: &Path, target: &Target, cash: u32) -> PathBuf {
        save_menu::write_target(root, target, &native(cash)).unwrap()
    }

    /// Stops in a row each get their own slot, a player's own save of the same
    /// name is never replaced, and only a full set reuses the first name.
    #[test]
    fn emergency_names_are_free_names_and_never_replace_a_players_save() {
        let scratch = ScratchDirectory::new("EMERGENCY_SAVE_NAMES");
        let root = scratch.0.join("profile");
        assert_eq!(target(&root).unwrap(), Target::NewName(NAME.into()));

        // The player's own save with that name is skipped, not replaced.
        write(&root, &Target::NewName(NAME.into()), 111);
        assert_eq!(target(&root).unwrap(), Target::NewName(format!("{NAME} 2")));
        for number in 2..=KEPT {
            let next = target(&root).unwrap();
            assert_eq!(next, Target::NewName(format!("{NAME} {number}")));
            write(&root, &next, number as u32);
        }
        // A full set replaces the least recently written slot, and the rest stay.
        let full = target(&root).unwrap();
        assert!(matches!(&full, Target::ExistingSlot(id) if id.starts_with(NAME)));
        write(&root, &full, 999);
        assert_eq!(save_menu::list_slots(&root).unwrap().len(), KEPT);
    }
}
