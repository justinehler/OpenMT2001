//! Native auction entry/return for the ordinary shared camera owner.
use super::*;

// Only the worker's auction requests call these. Denying dead code makes a
// build that loses those calls fail instead of silently keeping the city view.
#[deny(dead_code)]
impl Producer {
    pub(in crate::intro) fn activate_auction(
        &mut self,
        camera: &mut CameraSample,
    ) -> Result<u32, String> {
        self.core.activate_auction(camera)
    }
    pub(in crate::intro) fn restore_auction(
        &mut self,
        camera: &mut CameraSample,
    ) -> Result<(), String> {
        self.core.restore_auction(camera)
    }
}
impl Core {
    /// The room camera (raw kind 16) is installed until `restore_auction`.
    pub(super) fn room_open(&self) -> bool {
        self.auction_return.is_some()
    }
    fn activate_auction(&mut self, camera: &mut CameraSample) -> Result<u32, String> {
        if self.auction_return.is_some() {
            return Err("Auction camera is already active".into());
        }
        // 464b22 retains the complete city record before 483610/4e06c0.
        // This is a return cut, never a second evolving camera authority.
        let previous = (self.capture().records()[0], self.script_driven);
        let result = (|| {
            self.owner.initialize_auction()?;
            self.script_driven = true;
            self.owner.central(script::input(
                super::super::CameraCallbackInput {
                    keys: [false; 4],
                    drag: [0; 2],
                    buttons: [false; 2],
                },
                false,
                50,
                false,
                false,
            ))?;
            let pose = self.owner.sample(0.)?;
            camera.eye = pose.eye.map(f32::from_bits);
            camera.target = pose.target.map(f32::from_bits);
            camera.up = pose.up.map(f32::from_bits);
            Ok(u32::from_le_bytes(std::array::from_fn(|i| {
                previous.0[0xa8 + i]
            })))
        })();
        if result.is_err() {
            self.restore_auction_cut(previous);
        } else {
            self.auction_return = Some(previous);
        }
        result
    }
    fn restore_auction(&mut self, camera: &mut CameraSample) -> Result<(), String> {
        let previous = self
            .auction_return
            .take()
            .ok_or("Auction camera has no return cut")?;
        self.restore_auction_cut(previous);
        // 464cca restores the retained record, without recomputing its sample.
        let pose = self.owner.sampled();
        camera.eye = pose.eye.map(f32::from_bits);
        camera.target = pose.target.map(f32::from_bits);
        camera.up = pose.up.map(f32::from_bits);
        Ok(())
    }
    fn restore_auction_cut(&mut self, previous: (RawRecord, bool)) {
        let mut rows = self.capture().into_records();
        rows[0] = previous.0;
        self.owner.restore(Capture::from_records(rows));
        self.script_driven = previous.1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn auction_entry_samples_the_room_owner_and_restores_the_city_primary() -> Result<(), String> {
        let mut owner = new_process_owner()?;
        owner.set_kind(6);
        let mut core = Core::new(owner);
        let initial = super::super::tests::fresh();
        let mut camera = initial.camera;
        core.project(camera)?;
        let mut rows = core.capture().into_records();
        rows[0][0xa8..0xac].copy_from_slice(&2u32.to_le_bytes());
        core.owner.restore(Capture::from_records(rows));
        let previous = core.capture();
        let city = camera;
        assert_eq!(core.activate_auction(&mut camera)?, 2);
        assert_eq!(core.kind(), 16);
        let expected = crate::auction_scene::initial_camera();
        for (actual, expected) in camera
            .eye
            .into_iter()
            .chain(camera.target)
            .zip(expected.eye.into_iter().chain(expected.target))
        {
            assert!(
                (actual - expected).abs() < 0.000001,
                "{actual} != {expected}"
            );
        }
        assert_eq!(core.capture().records()[1], previous.records()[1]);
        assert!(core.activate_auction(&mut camera).is_err());
        // The room remains on the same owner: the script event path can
        // replace kind 16 with a free camera and change the render pose.
        let selection = crate::selection::Assets::descriptor_test_assets(vec![], [0; 116]);
        let mut view = View {
            active: Controls { camera, ..initial },
            normal_return: None,
            strategic: false,
        };
        core.event(&mut view, Event::ScriptKind(6), Resolved::Local, &selection)?;
        core.owner
            .script(openmt2001::camera::script_api::Request::Set(
                openmt2001::camera::script_api::Property::X,
                44f32.to_bits(),
            ))?;
        core.owner.central(script::input(
            super::super::super::CameraCallbackInput {
                keys: [false; 4],
                drag: [0; 2],
                buttons: [false; 2],
            },
            false,
            50,
            false,
            false,
        ))?;
        let pose = core.owner.sample(0.)?;
        assert_eq!(pose.eye[0], 44f32.to_bits());
        core.restore_auction(&mut camera)?;
        assert_eq!(core.capture(), previous);
        assert_eq!(camera.eye, city.eye);
        assert_eq!(camera.target, city.target);
        assert_eq!(camera.up, city.up);
        Ok(())
    }

    /// A player in Strategic View when an auction room opens keeps a coherent
    /// camera publication: the original switches the interface to the room
    /// mode when it prepares the room (0x465490) and restores the retained mode
    /// when the room finishes (0x464bf0), while the raw primary is the room
    /// camera, kind 16, in between.
    #[test]
    fn strategic_view_survives_auction_entry_and_return_without_poisoning_the_producer()
    -> Result<(), String> {
        let (publisher, reader) = crate::save_menu::camera_source::routing_test_fixture();
        let initial = Initial::prepare(None, Some(0), super::super::tests::fresh())?;
        let mut parked = Some(new_process_owner()?);
        let mut producer = Producer::attach(&mut parked, publisher, &initial)?;
        let strategic = crate::navigation::strategic_camera(0.);
        let entered = producer.navigate(initial.active, None, strategic)?;
        assert!(entered.strategic);
        producer.commit(entered.active.camera, 3)?;
        let before = reader.read_serial(0)?;
        assert_eq!((before.interface_mode(), producer.kind()), (3, 4));

        let mut camera = entered.active.camera;
        assert_eq!(producer.activate_auction(&mut camera)?, 0);
        assert_eq!(producer.kind(), 16);
        // Every ordinary UI pass (key, click, Finance icon) re-publishes the
        // view with the interface mode that will be restored.
        producer.commit(camera, 3)?;
        assert!(producer.error().is_none());
        let room = reader.read_serial(0)?;
        assert_eq!(room.interface_mode(), 3);
        assert_eq!(
            u32::from_le_bytes(room.capture().records()[0][..4].try_into().unwrap()),
            16
        );

        producer.restore_auction(&mut camera)?;
        producer.commit(camera, 3)?;
        assert_eq!(producer.kind(), 4);
        assert!(producer.error().is_none());
        assert_eq!(reader.read_serial(0)?.capture(), before.capture());
        producer.retire().1
    }

    #[test]
    fn kind_16_under_strategic_host_mode_is_coherent_only_while_the_room_is_open() {
        use super::super::tests::row;
        let strategic = |kind| Capture::from_records([row(3, kind, [0.; 3], [1.; 3]); 2]);
        assert!(coherent(strategic(16), 3, true).is_ok());
        assert!(coherent(strategic(16), 3, false).is_err());
        // Only the room camera is allowed under the room; other kinds still disagree.
        assert!(coherent(strategic(6), 3, true).is_err());
        assert!(coherent(strategic(4), 3, false).is_ok());
        // City mode never checked the kind.
        assert!(coherent(strategic(16), 0, false).is_ok());
    }

    /// Every city sub-state the room can open over (normal view, block and
    /// district cameras, building camera, resident follow) returns to the very
    /// record it left, and stays coherent in city mode while the room is open.
    #[test]
    fn each_city_camera_kind_returns_unchanged_after_an_auction_room() -> Result<(), String> {
        for kind in [6, 9, 10, 11, 12, 13] {
            let mut owner = new_process_owner()?;
            owner.set_kind(kind);
            let mut core = Core::new(owner);
            let initial = super::super::tests::fresh();
            let mut camera = initial.camera;
            core.project(camera)?;
            let before = core.capture();
            assert_eq!(core.kind(), kind);
            core.activate_auction(&mut camera)?;
            assert_eq!(core.kind(), 16, "kind {kind}");
            assert!(coherent(core.capture(), 0, true).is_ok());
            core.restore_auction(&mut camera)?;
            assert_eq!(core.capture(), before, "kind {kind}");
            assert!(!core.room_open());
        }
        Ok(())
    }

    /// A game loaded in Strategic View, a room opening afterwards, a save taken
    /// in the room (menu Save or autosave read the same published cut), and the
    /// load of that save: every step keeps the producer healthy and the final
    /// attachment is the strategic view the room retained.
    #[test]
    fn strategic_view_loaded_then_room_then_save_then_load_round_trips() -> Result<(), String> {
        use super::super::tests::{fresh, pair};
        let initial = Initial::prepare(Some(pair()), Some(3), fresh())?;
        assert!(initial.strategic());
        let (publisher, reader) = crate::save_menu::camera_source::routing_test_fixture();
        let mut parked = Some(new_process_owner()?);
        let mut producer = Producer::attach(&mut parked, publisher, &initial)?;
        let pre_room = producer.capture().records()[0];
        let mut camera = initial.active.camera;
        producer.activate_auction(&mut camera)?;
        producer.commit(camera, 3)?;
        assert!(producer.error().is_none());
        let saved = reader.read_serial(0)?;
        assert_eq!(saved.interface_mode(), 3);
        let mut records = saved.capture().into_records();
        assert_eq!(u32::from_le_bytes(records[0][..4].try_into().unwrap()), 16);
        // The auction record of that save holds the pre-room primary.
        assert!(crate::save_menu::camera_records::room_return(
            &mut records,
            3,
            Some(pre_room)
        )?);
        assert_eq!(records[0], pre_room);
        let loaded = Initial::prepare(Some(Capture::from_records(records)), Some(3), fresh())?;
        assert!(loaded.strategic());
        producer.retire().1
    }

    /// A save made in the Strategic View room, loaded, then the room ends: the
    /// camera is the strategic overview (kind 4, strategic pose), never a block
    /// camera under the strategic interface.
    #[test]
    fn strategic_room_save_loads_and_ends_on_the_strategic_overview() -> Result<(), String> {
        use super::super::tests::{fresh, pair};
        use openmt2001::save_menu::camera_records::strategic_sampled_eye as strategic_eye;
        let initial = Initial::prepare(Some(pair()), Some(3), fresh())?;
        let (publisher, reader) = crate::save_menu::camera_source::routing_test_fixture();
        let mut parked = Some(new_process_owner()?);
        let mut producer = Producer::attach(&mut parked, publisher, &initial)?;
        let pre_room = producer.capture().records()[0];
        let mut camera = initial.active.camera;
        producer.activate_auction(&mut camera)?;
        producer.commit(camera, 3)?;
        let records = reader.read_serial(0)?.capture().into_records();
        producer.retire().1?;
        // Load side: the save's retained record, else the substitute, give the
        // same strategic overview.
        let record_eye: [f32; 3] = std::array::from_fn(|axis| {
            f32::from_le_bytes(
                pre_room[0x4c + 4 * axis..0x50 + 4 * axis]
                    .try_into()
                    .unwrap(),
            )
        });
        for retained in [Some(pre_room), None] {
            let expected_eye = if retained.is_some() {
                record_eye
            } else {
                strategic_eye()
            };
            let mut rows = records;
            assert!(crate::save_menu::camera_records::room_return(
                &mut rows, 3, retained
            )?);
            let loaded = Initial::prepare(Some(Capture::from_records(rows)), Some(3), fresh())?;
            assert!(loaded.strategic());
            assert_eq!(loaded.active.camera.eye, expected_eye);
            let (publisher, _reader) = crate::save_menu::camera_source::routing_test_fixture();
            let mut slot = Some(new_process_owner()?);
            let mut producer = Producer::attach(&mut slot, publisher, &loaded)?;
            let mut camera = loaded.active.camera;
            producer.activate_auction(&mut camera)?;
            producer.restore_auction(&mut camera)?;
            producer.commit(camera, 3)?;
            assert_eq!(producer.kind(), 4);
            assert_eq!(camera.eye, expected_eye);
            producer.retire().1?;
        }
        Ok(())
    }
}
