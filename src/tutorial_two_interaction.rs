//! Script-driven prompt position and 3D pick admission for Tutorial 2.
//!
//! The supplied TUTORIAL2/hub.lua requests these operations. The script does
//! not specify the renderer's hit-test details, so callers must pass only a
//! committed navigation pick from the existing scene selection path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// A single block selection in Strategic View.
    Block {
        category_id: u32,
    },
    /// A double-click that enters the selected block from Strategic View.
    BlockEntry {
        category_id: u32,
    },
    /// Ordinary city view picks a property descriptor without a building.
    BlockPavement {
        category_id: u32,
    },
    /// An ordinary double-click opens the selected property's toolbar.
    BlockAction {
        category_id: u32,
    },
    Building {
        slot: usize,
    },
    /// Left double-click on a selected building in ordinary city view.
    BuildingAction {
        slot: usize,
    },
}

impl Pick {
    pub fn action(self) -> Self {
        match self {
            Self::Block { category_id } => Self::BlockEntry { category_id },
            Self::BlockPavement { category_id } => Self::BlockAction { category_id },
            Self::Building { slot } => Self::BuildingAction { slot },
            action => action,
        }
    }
    pub fn is_action(self) -> bool {
        matches!(
            self,
            Self::BlockEntry { .. } | Self::BlockAction { .. } | Self::BuildingAction { .. }
        )
    }
    pub fn inputs(self, changed: bool, double: bool) -> Vec<Self> {
        let mut picks = Vec::with_capacity(2);
        if changed {
            picks.push(self);
        }
        if double {
            picks.push(self.action());
        }
        picks
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    offset: [f32; 2],
    gate: Gate,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Gate {
    // 4c2b30/4c2b80 enable common picking and clear both filter flags.
    #[default]
    Unrestricted,
    Disabled,
    Block(Option<u32>),
    Building(Option<usize>),
}

impl State {
    /// 4db740 independently stores numeric x/y values on the prompt widget.
    /// Missing or nonnumeric arguments leave that axis unchanged.
    pub fn position_prompt_parts(&mut self, x: Option<f32>, y: Option<f32>) {
        if let Some(x) = x {
            self.offset[0] = x;
        }
        if let Some(y) = y {
            self.offset[1] = y;
        }
    }

    pub fn prompt_offset(&self) -> [f32; 2] {
        self.offset
    }

    pub fn has_pick_gate(&self) -> bool {
        !matches!(self.gate, Gate::Unrestricted | Gate::Disabled)
    }

    pub fn hover_mode(&self) -> crate::picking::HoverMode {
        use crate::picking::HoverMode;
        match self.gate {
            Gate::Disabled => HoverMode::Disabled,
            Gate::Unrestricted => HoverMode::Unrestricted(None),
            Gate::Block(id) => HoverMode::Blocks(id),
            Gate::Building(id) => HoverMode::SelectedBuildings(id.map(|id| id as u32)),
        }
    }

    /// 4c3074 excludes other runtime building IDs before the depth query.
    pub fn building_restriction(&self) -> Option<u32> {
        match self.gate {
            Gate::Building(Some(slot)) => Some(slot as u32),
            _ => None,
        }
    }

    /// 43dee0: an enabled block gate without a target admits no category.
    pub fn permits_navigator_hover(&self, category_id: u32) -> bool {
        match self.gate {
            Gate::Block(expected) => expected == Some(category_id),
            _ => true,
        }
    }

    pub fn restriction(&self) -> crate::picking::Restriction {
        match self.gate {
            Gate::Disabled | Gate::Unrestricted => crate::picking::Restriction::None,
            Gate::Block(id) => crate::picking::Restriction::Block(id),
            Gate::Building(id) => crate::picking::Restriction::Building(id.map(|id| id as u32)),
        }
    }

    pub fn positioned_point(&self, point: [f32; 2]) -> [f32; 2] {
        [point[0] + self.offset[0], point[1] + self.offset[1]]
    }

    pub fn disable_all_picking(&mut self) {
        self.gate = Gate::Disabled;
    }

    pub fn enable_block_picking(&mut self, category_id: Option<u32>) {
        // 4db970 clears the building gate when it enables block picks.
        self.gate = Gate::Block(category_id);
    }

    /// The original script also uses an optional building slot in later
    /// tutorials. Tutorial 2 passes no argument, meaning any building.
    pub fn enable_building_picking(&mut self, slot: Option<usize>) {
        // 4db9e0 clears the block gate. Missing argument stores -1 (any).
        self.gate = Gate::Building(slot);
    }

    /// Normalize an existing scene hit according to 4c2ba0/4c3020. Block
    /// picking tests the property descriptor, not a building on that property.
    /// Building-only picking in ordinary view walks the selected property's
    /// building chain; overview still selects property descriptors.
    pub fn scene_pick(
        &self,
        category_id: u32,
        building_slot: Option<usize>,
        strategic: bool,
        selected_category: Option<u32>,
    ) -> Option<Pick> {
        let block = if strategic {
            Pick::Block { category_id }
        } else {
            Pick::BlockPavement { category_id }
        };
        let pick = match self.gate {
            Gate::Disabled => return None,
            Gate::Block(_) => block,
            Gate::Building(_) if strategic => block,
            Gate::Building(_) if selected_category != Some(category_id) => return None,
            Gate::Building(_) => Pick::Building {
                slot: building_slot?,
            },
            Gate::Unrestricted => match (strategic, building_slot) {
                (false, Some(slot)) => Pick::Building { slot },
                _ => block,
            },
        };
        self.callback(pick).map(|_| pick)
    }

    /// Native 4c3929/4c3979 send 0 before the block UI/camera, 4c3beb/
    /// 4c3cf6 send 1 before a block action, 4c3958 sends 2 before camera13,
    /// and 4c3c82 sends 3 before the building-action UI. Neither producer
    /// branches on the catch's presence or Lua result (4d5fb0).
    pub fn callback(&self, pick: Pick) -> Option<i32> {
        let (value, category, building, strategic) = match pick {
            Pick::Block { category_id } => (0, Some(category_id), None, true),
            Pick::BlockEntry { category_id } => (1, Some(category_id), None, true),
            Pick::BlockPavement { category_id } => (0, Some(category_id), None, false),
            Pick::BlockAction { category_id } => (1, Some(category_id), None, false),
            Pick::Building { slot } => (2, None, Some(slot), false),
            Pick::BuildingAction { slot } => (3, None, Some(slot), false),
        };
        let admitted = match self.gate {
            Gate::Disabled => false,
            Gate::Unrestricted => true,
            // 4c2c51 admits all property descriptors for -1 in ordinary
            // view. Overview does not use -1 as a wildcard: 4c2dcd passes
            // it to 4dfba0, whose signed lookup has no lower-bound check.
            // Keep invalid overview IDs rejected instead of reading before
            // the descriptor pool (the navigator also compares IDs directly).
            Gate::Block(None) => category.is_some() && !strategic,
            Gate::Block(Some(expected)) => category == Some(expected),
            Gate::Building(_) if strategic => true,
            Gate::Building(None) => building.is_some(),
            Gate::Building(Some(expected)) => building == Some(expected),
        };
        admitted.then_some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picked3d_left_press_and_double_click_sequences() {
        for (selection, action) in [
            (
                Pick::Block { category_id: 8 },
                Pick::BlockEntry { category_id: 8 },
            ),
            (Pick::Building { slot: 7 }, Pick::BuildingAction { slot: 7 }),
            (
                Pick::BlockPavement { category_id: 8 },
                Pick::BlockAction { category_id: 8 },
            ),
        ] {
            assert_eq!(selection.inputs(true, false), vec![selection]);
            assert_eq!(selection.inputs(true, true), vec![selection, action]);
            assert_eq!(selection.inputs(false, true), vec![action]);
            assert!(selection.inputs(false, false).is_empty());
        }
    }
    #[test]
    fn picked3d_native_scene_filters_keep_overview_and_pavement_distinct() {
        let mut state = State::default();
        state.enable_block_picking(None);
        assert_eq!(
            state.scene_pick(8, Some(7), false, None),
            Some(Pick::BlockPavement { category_id: 8 })
        );
        assert_eq!(state.scene_pick(8, Some(7), true, None), None);
        state.enable_block_picking(Some(8));
        assert_eq!(
            state.scene_pick(8, Some(7), false, None),
            Some(Pick::BlockPavement { category_id: 8 })
        );
        assert_eq!(state.scene_pick(9, Some(7), false, None), None);
        state.enable_building_picking(Some(7));
        assert_eq!(
            state.scene_pick(8, Some(7), false, Some(8)),
            Some(Pick::Building { slot: 7 })
        );
        assert_eq!(state.scene_pick(9, Some(7), false, Some(8)), None);
        assert_eq!(state.scene_pick(8, Some(6), false, Some(8)), None);
        assert_eq!(state.scene_pick(8, None, false, Some(8)), None);
        assert_eq!(
            state.scene_pick(8, Some(7), true, Some(9)),
            Some(Pick::Block { category_id: 8 })
        );
        state.enable_building_picking(None);
        assert_eq!(
            state.scene_pick(8, Some(6), false, Some(8)),
            Some(Pick::Building { slot: 6 })
        );
        state.disable_all_picking();
        assert_eq!(state.scene_pick(8, Some(6), false, Some(8)), None);
    }
    #[test]
    fn tutorial_two_position_and_pick_sequence() {
        let mut state = State::default();
        assert_eq!(state.prompt_offset(), [0., 0.]);
        state.disable_all_picking();
        assert_eq!(state.callback(Pick::Block { category_id: 8 }), None);
        state.position_prompt_parts(Some(0.), Some(150.));
        state.enable_block_picking(Some(8)); // Indiana Avenue in the original board.
        assert_eq!(state.positioned_point([320., 240.]), [320., 390.]);
        assert_eq!(state.callback(Pick::Block { category_id: 8 }), Some(0));
        assert_eq!(state.callback(Pick::BlockEntry { category_id: 8 }), Some(1));
        assert_eq!(state.callback(Pick::Block { category_id: 7 }), None);
        assert_eq!(state.callback(Pick::Building { slot: 0 }), None);
        state.disable_all_picking();
        state.position_prompt_parts(Some(0.), Some(0.));
        state.position_prompt_parts(Some(0.), Some(-100.));
        state.enable_building_picking(None);
        assert_eq!(state.positioned_point([320., 240.]), [320., 140.]);
        assert_eq!(state.callback(Pick::Building { slot: 0 }), Some(2));
        assert_eq!(state.callback(Pick::Building { slot: 8 }), Some(2));
        assert_eq!(state.callback(Pick::Block { category_id: 8 }), Some(0));
        state.disable_all_picking();
        state.enable_block_picking(Some(8));
        assert_eq!(state.callback(Pick::Block { category_id: 8 }), Some(0));
        assert_eq!(state.callback(Pick::BlockEntry { category_id: 8 }), Some(1));
        assert_eq!(state.callback(Pick::Building { slot: 0 }), None);
        state.disable_all_picking();
        state.enable_building_picking(Some(8));
        assert_eq!(state.callback(Pick::Building { slot: 8 }), Some(2));
        assert_eq!(state.callback(Pick::Building { slot: 7 }), None);
        state.enable_block_picking(None);
        assert_eq!(state.callback(Pick::Block { category_id: 8 }), None);
    }

    #[test]
    #[ignore = "requires the supplied original Tutorial 2 script"]
    fn original_tutorial_two_script_requests_match_policy() {
        let path = crate::fixtures::path("ORIGINAL_SCRIPTS").join("TUTORIAL2/hub.lua");
        let script = std::fs::read_to_string(path).expect("supplied Tutorial 2 hub.lua");
        for call in [
            "Interface.PositionPrompt(0, 150)",
            "Interface.PositionPrompt(0, 0)",
            "Interface.PositionPrompt(0,-100)",
            "Interface.EnableBlockPicking(INDIANA_AVENUE)",
            "Interface.EnableBuildingPicking()",
            "if a == 1 and g_currentprompt == 5 then",
        ] {
            assert!(script.contains(call), "original Tutorial 2 changed: {call}");
        }
        assert_eq!(
            script
                .matches("Interface.EnableBlockPicking(INDIANA_AVENUE)")
                .count(),
            2
        );
    }

    #[test]
    #[ignore = "requires original v1.4 mc.exe"]
    fn original_native_picked_3d_callback_codes() {
        let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
        let image = crate::pe::PeImage::parse(&bytes).unwrap();
        assert_eq!(image.at(0x54cd98, 9).unwrap(), b"Picked3D\0");
        let table = |address: u32, count: usize| {
            image
                .at(address, count * 4)
                .unwrap()
                .chunks_exact(4)
                .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
                .collect::<Vec<_>>()
        };
        // Native class4 categories select 4c391f on a single click and
        // 4c3bdd on a double click; each tests strategic interface mode3.
        assert_eq!(
            table(0x4c39ac, 4),
            vec![0x4c38f5, 0x4c38f5, 0x4c38f5, 0x4c391f]
        );
        assert_eq!(
            table(0x4c3d28, 4),
            vec![0x4c3bbd, 0x4c3bdd, 0x4c3d25, 0x4c3d25]
        );
        assert_eq!(image.at(0x4c3d38, 9).unwrap(), &[0, 0, 3, 1, 3, 3, 3, 3, 2]);
        assert_eq!(image.at(0x4c3924, 3).unwrap(), &[0x83, 0xf8, 3]);
        assert_eq!(image.at(0x4c3be2, 3).unwrap(), &[0x83, 0xf8, 3]);
        // Verify the event name and invoker as well as the argument; adjacent
        // 41f290 panel-mode arguments are not Picked3D callback evidence.
        for (address, code) in [
            (0x4c3929, 0),
            (0x4c3979, 0),
            (0x4c3beb, 1),
            (0x4c3cf6, 1),
            (0x4c3958, 2),
            (0x4c3c82, 3),
        ] {
            assert_eq!(image.at(address, 2).unwrap(), &[0x6a, code]);
            assert_eq!(image.at(address + 2, 1).unwrap(), &[0x68]);
            assert_eq!(
                u32::from_le_bytes(image.at(address + 3, 4).unwrap().try_into().unwrap()),
                0x54cd98
            );
            assert_eq!(image.at(address + 12, 1).unwrap(), &[0xe8]);
            let displacement =
                i32::from_le_bytes(image.at(address + 13, 4).unwrap().try_into().unwrap());
            assert_eq!(
                address.wrapping_add(17).wrapping_add(displacement as u32),
                0x4d5fb0
            );
        }
    }
}
