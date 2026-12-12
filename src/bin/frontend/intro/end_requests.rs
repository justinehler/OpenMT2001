//! Admission while the ordered offline End presentation owns the session.
use super::FreshRequest;

#[derive(Default)]
pub(super) struct EndRequests {
    // Never replay these requests, even after End completes. The draw thread
    // polls their channels before consuming the destination Status. Keep them
    // connected until that thread retires the city and this worker exits.
    retired: Vec<FreshRequest>,
}

impl EndRequests {
    pub(super) fn admit(
        &mut self,
        request: Option<FreshRequest>,
        pending: bool,
    ) -> Option<FreshRequest> {
        let request = request?;
        if !pending
            || matches!(
                request,
                FreshRequest::Status { .. } | FreshRequest::LogicTick(_) | FreshRequest::Focus(_)
            )
        {
            Some(request)
        } else {
            // Per-frame subscriptions and input have no waiting UI owner.
            // Discard them immediately so slow presentation cannot accumulate
            // one retired request per rendered frame.
            match request {
                FreshRequest::Chat(..)
                | FreshRequest::Card(_)
                | FreshRequest::AuctionButton(_)
                | FreshRequest::Stats(_)
                | FreshRequest::ScenarioReminder
                | FreshRequest::DismissMarketShare
                | FreshRequest::ReportActivity(_)
                | FreshRequest::WatchOperations(_)
                | FreshRequest::WatchResidentReport(_)
                | FreshRequest::WatchAuctionMap(_)
                | FreshRequest::ToggleSpeed
                | FreshRequest::StepSpeed { .. }
                | FreshRequest::ComparisonMode(_)
                | FreshRequest::DismissPrompt(_, None)
                | FreshRequest::TutorialLink
                | FreshRequest::TutorialControl(_)
                | FreshRequest::TutorialProducer { .. }
                | FreshRequest::TutorialPick(_)
                | FreshRequest::WindowTexturePublished(_)
                | FreshRequest::WatchStrategic(_)
                | FreshRequest::WatchPlanning(_)
                | FreshRequest::ClearBuildPreview => {}
                #[cfg(test)]
                FreshRequest::Run(_) => {}
                _ => self.retired.push(request),
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live_host::camera_bridge::{EndEffect, EndPresentation};
    use std::sync::mpsc;

    #[test]
    fn end_keeps_inflight_world_replies_alive_until_menu_retirement() {
        let mut requests = EndRequests::default();
        let (roads, road_reply) = mpsc::channel();
        let (residents, resident_reply) = mpsc::channel();
        let (transport, transport_reply) = mpsc::channel();
        for request in [
            FreshRequest::Vehicles { reply: roads },
            FreshRequest::Residents { reply: residents },
            FreshRequest::Transport { reply: transport },
            FreshRequest::Run(true),
        ] {
            assert!(requests.admit(Some(request), true).is_none());
        }
        // The real draw loop polls world replies before End effects. A dropped
        // reply makes it exit and drop StopFireworks without acknowledging it.
        assert!(matches!(
            road_reply.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
        assert!(matches!(
            resident_reply.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
        assert!(matches!(
            transport_reply.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
        for step in [
            EndPresentation::StopFireworks,
            EndPresentation::HideScenes,
            EndPresentation::ResetTransport,
            EndPresentation::Mode0,
            EndPresentation::Mode4,
            EndPresentation::Frontend,
        ] {
            let effect = EndEffect::new(step);
            assert!(effect.apply(|_, _| Ok(true)).unwrap());
            assert!(effect.completed().unwrap());
        }
        // Completion must not replay retired work or drop its channels before
        // the draw loop has consumed the destination Status and left the city.
        let (reply, _status) = mpsc::channel();
        assert!(matches!(
            requests.admit(
                Some(FreshRequest::Status {
                    camera: [0.; 3],
                    reply
                }),
                false
            ),
            Some(FreshRequest::Status { .. })
        ));
        assert!(matches!(
            road_reply.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
        drop(requests);
        assert!(matches!(
            road_reply.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
        assert!(matches!(
            resident_reply.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
        assert!(matches!(
            transport_reply.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
    }

    #[test]
    fn end_admits_status_and_clock_without_accumulating_input_or_replaying_work() {
        let mut requests = EndRequests::default();
        let (reply, _status) = mpsc::channel();
        let (clock, _sample) = mpsc::channel();
        for request in [
            FreshRequest::Status {
                camera: [0.; 3],
                reply,
            },
            FreshRequest::LogicTick(clock),
        ] {
            assert!(requests.admit(Some(request), true).is_some());
        }
        for _ in 0..10_000 {
            assert!(
                requests
                    .admit(Some(FreshRequest::Run(true)), true)
                    .is_none()
            );
            assert!(
                requests
                    .admit(Some(FreshRequest::DismissPrompt(1, None)), true)
                    .is_none()
            );
        }
        assert!(requests.retired.is_empty());
        assert!(
            requests
                .admit(Some(FreshRequest::Run(true)), false)
                .is_some()
        );
        assert!(requests.admit(None, true).is_none());
    }
}
