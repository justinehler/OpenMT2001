use super::camera_bridge;

/// One room-start cut from the current owner, or the session's loaded records
/// when headless. The word callback carries this cut through the u32 command seam.
pub(super) struct AuctionCamera<'a> {
    source: Option<(
        &'a openmt2001::save_menu::camera_source::Reader,
        openmt2001::level_startup::SourceEpoch,
    )>,
    loaded: Option<[[u8; 196]; 2]>,
    primary: Option<[u8; 196]>,
}
impl<'a> AuctionCamera<'a> {
    pub(super) fn new(
        source: Option<(
            &'a openmt2001::save_menu::camera_source::Reader,
            openmt2001::level_startup::SourceEpoch,
        )>,
        loaded: Option<[[u8; 196]; 2]>,
    ) -> Self {
        Self {
            source,
            loaded,
            primary: None,
        }
    }
    pub(super) fn word(
        &mut self,
        index: u8,
        bridge: &mut Option<camera_bridge::Worker>,
    ) -> Result<u32, String> {
        if index >= 49 {
            return Err("Auction camera word outside primary record".into());
        }
        if index == 0 {
            let records = if let Some(worker) = bridge {
                worker
                    .request(camera_bridge::Operation::RawCapture)
                    .map_err(|e| e.to_string())?
                    .raw_capture
                    .ok_or("Auction raw camera capture absent")?
                    .cameras
                    .into_records()
            } else if let Some((source, epoch)) = self.source {
                source.read(epoch)?.capture().into_records()
            } else {
                // A fresh headless session has neither a camera owner nor a
                // loaded camera bank. Nothing can observe the room camera
                // there, so keep the snapshot words zero rather than stopping
                // the session.
                self.loaded.unwrap_or([[0; 196]; 2])
            };
            self.primary = Some(records[0]);
        }
        let raw = self
            .primary
            .as_ref()
            .ok_or("Auction camera capture has not begun")?;
        let at = usize::from(index) * 4;
        Ok(u32::from_le_bytes(raw[at..at + 4].try_into().unwrap()))
    }
}

#[cfg(test)]
mod auction_camera_tests {
    use super::*;

    #[test]
    fn room_camera_captures_live_owner_once_before_activation() {
        use openmt2001::camera::bank::Capture;
        let records = [
            std::array::from_fn(|i| (i as u8).wrapping_mul(37)),
            [0x5a; 196],
        ];
        let capture = Capture::from_records(records);
        let (mut worker, mut inbox) = camera_bridge::channel(489);
        let ui = std::thread::spawn(move || {
            for raw in [false, true] {
                inbox
                    .wait_service(std::time::Duration::from_secs(10), |operation| {
                        if raw {
                            assert!(matches!(operation, camera_bridge::Operation::RawCapture));
                        } else {
                            assert!(matches!(
                                operation,
                                camera_bridge::Operation::Install { .. }
                            ));
                        }
                        Ok(camera_bridge::Observation {
                            raw_capture: raw.then_some(camera_bridge::SaveCapture {
                                cameras: capture,
                                interface_mode: Ok(0),
                            }),
                            current: camera_bridge::Pose {
                                eye: [0; 3],
                                target: [0; 3],
                                up: [0; 3],
                            },
                            sampled: None,
                            task_effects: vec![],
                            strategic_writeback: None,
                            finalization_fault: None,
                        })
                    })
                    .unwrap();
            }
            // Closing the endpoint makes any accidental second capture fail.
        });
        worker
            .request(camera_bridge::Operation::Install {
                property: None,
                capture: Box::new(capture),
                admission: camera_bridge::Admission::default(),
            })
            .unwrap();
        let mut bridge = Some(worker);
        let mut camera = AuctionCamera::new(None, Some([[0; 196]; 2]));
        for index in 0..49 {
            let at = usize::from(index) * 4;
            assert_eq!(
                camera.word(index, &mut bridge).unwrap(),
                u32::from_le_bytes(records[0][at..at + 4].try_into().unwrap())
            );
        }
        ui.join().unwrap();
    }

    #[test]
    fn headless_room_camera_keeps_all_loaded_words_and_zeroes_missing_state() {
        let primary = std::array::from_fn(|i| (i as u8).wrapping_mul(37));
        let mut camera = AuctionCamera::new(None, Some([primary, [0; 196]]));
        for index in 0..49 {
            let at = usize::from(index) * 4;
            assert_eq!(
                camera.word(index, &mut None).unwrap(),
                u32::from_le_bytes(primary[at..at + 4].try_into().unwrap())
            );
        }
        let mut fresh = AuctionCamera::new(None, None);
        assert!((0..49).all(|index| fresh.word(index, &mut None) == Ok(0)));
    }
}
