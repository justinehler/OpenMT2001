//! Interim approximation of the original ordered load-mode callback.
//! Remove this handoff when process_install can supply the complete typed UI
//! graph to the ordered consumer. This never certifies source load completion.
use super::{Inspection, camera_producer};
use camera_producer::{Event, Producer, Resolved, View};
use openmt2001::{flyby::CameraSample, gameplay_values::saved_view as values};

#[derive(Default)]
pub(super) struct Pending(Option<u32>);

impl Pending {
    pub(super) fn from_save(
        save: &openmt2001::save::SaveFile<'_>,
        current_player: u32,
    ) -> Result<Self, String> {
        // Engine saves already carry explicit host-view/auction metadata.
        // Their native clock can predate that UI change; preserve that route.
        if openmt2001::save::extension::Extension::parse(save)?.is_some() {
            return Ok(Self::default());
        }
        Ok(Self::new(save.clock()?.timing[4], current_player))
    }

    fn new(mode: u32, current_player: u32) -> Self {
        Self(
            (current_player != 0 && matches!(mode, values::CITY | values::STRATEGIC))
                .then_some(mode),
        )
    }

    /// Consume even on failure: a rejected load must not replay a partial turn.
    /// Matching views keep both saved camera records and their pose untouched.
    pub(super) fn apply(
        &mut self,
        producer: &mut Producer,
        view: &mut View,
        selection: &crate::selection::Assets,
        strategic: CameraSample,
    ) -> Result<(), String> {
        let event = if self.0 == Some(values::CITY) {
            // The live City View command changes the interface only. A normal
            // interface with a strategic raw camera is a valid saved state.
            Event::ChooseView {
                mode: values::CITY,
                strategic,
            }
        } else {
            // Enter through the live compass so the saved normal camera remains
            // available as the return view.
            Event::Compass { strategic }
        };
        self.apply_once(view.strategic, || {
            producer.event(view, event, Resolved::Local, selection)
        })
    }

    fn apply_once(
        &mut self,
        strategic: bool,
        change: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        let Some(mode) = self.0.take() else {
            return Ok(());
        };
        if strategic != (mode == values::STRATEGIC) {
            // These live view events have no picked object to resolve. The
            // world is paused behind UI-ready throughout this transaction.
            change()?;
        }
        Ok(())
    }

    /// Called only on cold adoption, after Inspection/text/camera construction,
    /// before publishing the view, sending UiCameraReady or drawing the city.
    pub(super) fn install(
        &mut self,
        view: &mut Inspection,
        selection: &crate::selection::Assets,
        strategic: CameraSample,
    ) -> Result<(), String> {
        let mut state = View::read(view);
        if let Some(producer) = &mut view.camera_producer {
            self.apply(producer, &mut state, selection, strategic)?;
            state.put(view);
            view.reframe_pending = true;
        }
        Ok(())
    }
}

/// Native auction saves lack the engine continuation used by the existing room
/// consumer. Refuse before loading a world or lending it process controllers.
/// Engine saves retain their existing validated auction-continuation route.
pub(super) fn validate_save(
    save: &openmt2001::save::SaveFile<'_>,
) -> Result<(), crate::load::Failure> {
    if openmt2001::save::extension::Extension::parse(save)?.is_none() {
        let timing = save.clock()?.timing;
        if timing[4] == values::AUCTION_INTERFACE || timing[5] == values::AUCTION_LOGIC {
            return Err(crate::load::Failure::UnsupportedAuction);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "interim_load_mode_tests.rs"]
mod tests;
