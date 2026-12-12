//! Original campaign and Sandbox setup, launching a retained city session.
use crate::{
    load::{ascii, level_labels, wrap_lines},
    ui::{self, Surface},
};
use openmt2001::content_path::ContentPath as _;
use openmt2001::{
    archive::ArchiveIndex,
    pe::PeImage,
    render::{PreparedScene, Renderer},
    texture::TextureSet,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[path = "singleplayer/custom.rs"]
mod custom;

const TUTORIAL_TITLE_COLORS: [u32; 4] = [0xffffb400, 0xffffb400, 0x80ffb400, 0x80ffb400];
const TUTORIAL_ROW_HEIGHT: f32 = 12.;
// 49cb18 reads generic texture 297 (68ae28 + 297 * 4).
const TUTORIAL_COMPLETION_TICK: usize = 297;
// 499817/49994e call original 43f510 with the Info8/Backing3 mesh bounds.
const SCENARIO_INFO_SCROLL: [f32; 4] = [588., 202., 604., 396.];
const SCENARIO_LIST_SCROLL: [f32; 4] = [303., 97., 319., 445.];
// 49b5b5/49b68d/49b6bb place three completion cups on each 12px list row.
const SCENARIO_ROW_HEIGHT: f32 = 12.;
const SCENARIO_CUP_EMPTY: usize = 296;

// Launch choices moved into the library with the Session inputs (#99).
pub use openmt2001::singleplayer_setup::{Difficulty, Preview, Setup};

#[cfg(test)]
mod campaign_picker_tests {
    use super::*;
    use openmt2001::level_catalog::{Catalog, Labels, Registration};

    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            Self(openmt2001::fixtures::unique_scratch("CAMPAIGN_PICKER"))
        }
        fn profile(&self) -> PathBuf {
            crate::campaign_store::profile_path(&self.0, b"Player")
        }
        /// A scripts directory giving every catalog level `players` as its
        /// `players.lua`.
        fn scripts(&self, catalog: &Catalog, players: &str) -> PathBuf {
            let root = self.0.join("scripts");
            for level in &catalog.levels {
                let directory = root.join(std::str::from_utf8(level.directory()).unwrap());
                fs::create_dir_all(&directory).unwrap();
                fs::write(directory.join("players.lua"), players).unwrap();
            }
            root
        }
    }
    const HUMAN_ONLY: &str = "Frontend.RegisterPlayer(0, HUMAN_PLAYER, HAT);";
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn catalog(ids: &[i32]) -> Catalog {
        let mut catalog = Catalog::default();
        for &id in ids {
            catalog
                .register(
                    Registration {
                        id,
                        directory: format!("level{id}").into_bytes(),
                        labels: Labels::Literal {
                            title: format!("Title {id}").into_bytes(),
                            description: format!("Description {id}").into_bytes(),
                        },
                        checksum: 0,
                    },
                    false,
                    true,
                )
                .unwrap();
            catalog.unlock(id as u32);
        }
        catalog
    }

    // Exercise production open, activation and label resolution with synthetic
    // panels; these tests need neither original files nor a graphics device.
    fn panel() -> SinglePlayer {
        let panel = || Panel {
            base: vec![],
            bounds: vec![[0., 0., 640., 480.]; 71],
        };
        SinglePlayer {
            custom: None,
            scenario: panel(),
            tutorial_panel: panel(),
            character_panel: panel(),
            highlight: ui::LobbyHighlight::default(),
            generic: vec![],
            characters: vec![],
            fonts: vec![],
            tab: vec![],
            scenario_list_fonts: vec![],
            scenario_list_tab: vec![],
            slot_fonts: vec![],
            slot_tab: vec![],
            title_fonts: vec![],
            title_tab: vec![],
            strings: vec![vec![]; 0x800],
            visible: false,
            character_screen: false,
            tutorial_screen: false,
            sandbox: false,
            difficulty: 2,
            scenario_id: Some(200003),
            scenario_rows: vec![],
            scenario_first: 0,
            tutorial_index: None,
            character: 0,
            inspected_slot: 0,
            biography_first: std::cell::Cell::new(0),
            name: vec![],
            catalog: None,
            scripts_root: PathBuf::new(),
            roster: None,
            profile_path: None,
            notices: Vec::new(),
            request: None,
            busy: false,
            message: None,
            description_first: 0,
            pointer_position: None,
            ui_tick: 0,
        }
    }

    mod tutorial_catalog_tests {
        use super::*;

        fn open(catalog: Catalog) -> SinglePlayer {
            let mut picker = panel();
            picker.scenario_list_tab = tutorial_test_font();
            picker.tutorial_panel.bounds.fill([700., 500., 710., 510.]);
            picker.tutorial_panel.bounds[8] = [32., 97., 316., 445.];
            picker.open_tutorial("Player", catalog, PathBuf::from("profile.lua"));
            picker
        }

        #[test]
        fn registered_flags_order_count_and_launch_targets() {
            let mut records = catalog(&[100042, 200021, 100019, 300017, 100085, 100006]);
            // Flags, rather than the identifier family or unlock state, decide
            // membership. A network-only record must still be excluded.
            records.levels[1].bytes[0x85c] = 1;
            records.levels[1].bytes[2] = 1;
            records.levels[2].bytes[0x85c] = 0;
            records.levels[3].bytes[0x85c] = 1;
            records.levels[4].bytes[1] = 0;
            records.levels[0].bytes[0x86c..0x870].fill(0);
            for (row, id) in [100042, 200021, 100006].into_iter().enumerate() {
                let mut picker = open(records.clone());
                assert_eq!(picker.count(), 5);
                assert_eq!(picker.hit([80., 105. + row as f32 * 12.]), Some(2 + row));
                picker.activate(2 + row);
                assert!(!picker.hover_pulses(Some(2 + row)));
                picker.activate(0);
                let setup = picker.request.take().expect("registered tutorial launches");
                assert!(matches!(setup.preview, Preview::Scenario(actual) if actual == id));
                assert!(matches!(setup.difficulty, Difficulty::Easy));
                assert_eq!(setup.character_index, 0);
            }
            let mut picker = open(records);
            assert_eq!(picker.hit([80., 141.]), None);
            assert!(!picker.hover_pulses(Some(5)));
            picker.activate(5);
            assert_eq!(picker.tutorial_index, Some(0));
        }

        #[test]
        fn populated_catalog_without_tutorials_stays_empty() {
            let mut picker = open(catalog(&[200021, 300017]));
            assert_eq!(picker.count(), 2);
            assert_eq!(picker.hit([80., 105.]), None);
            assert!(!picker.keyboard_enabled(0));
            picker.activate(2);
            picker.activate(0);
            assert!(picker.request.is_none());
        }

        #[test]
        fn expanded_catalog_launches_beyond_fallback_count() {
            let ids = (100100..100117).rev().collect::<Vec<_>>();
            let mut picker = open(catalog(&ids));
            assert_eq!(picker.count(), ids.len() + 2);
            let row = ids.len() - 1;
            assert_eq!(picker.hit([80., 105. + row as f32 * 12.]), Some(2 + row));
            picker.activate(2 + row);
            picker.activate(0);
            assert!(matches!(
                picker.request.unwrap().preview,
                Preview::Scenario(100100)
            ));
        }

        #[test]
        fn fixed_list_is_only_a_fallback_when_no_records_are_available() {
            let mut picker = open(Catalog::default());
            assert_eq!(picker.count(), 2 + crate::scenarios::TUTORIALS.len());
            picker.activate(3);
            picker.activate(0);
            assert!(
                matches!(picker.request.take().unwrap().preview, Preview::Scenario(id)
                if id == crate::scenarios::TUTORIALS[1].id)
            );
            picker.catalog = None;
            assert_eq!(picker.count(), 2 + crate::scenarios::TUTORIALS.len());
        }

        #[test]
        fn registered_literal_and_localized_rows_paint_their_own_details() {
            let mut records = catalog(&[100091, 100033]);
            records.levels[1].bytes[0x87c] = 1;
            records.levels[1].bytes[0x44..0x48].copy_from_slice(&21u32.to_le_bytes());
            records.levels[1].bytes[0x854..0x858].copy_from_slice(&22u32.to_le_bytes());
            let mut picker = open(records);
            picker.tab = picker.scenario_list_tab.clone();
            picker.title_tab = picker.tab.clone();
            picker.fonts = vec![Surface::solid(), Surface::solid()];
            picker.scenario_list_fonts = picker.fonts.clone();
            picker.title_fonts = picker.fonts.clone();
            picker.tutorial_panel.bounds[10] = [340., 97., 600., 117.];
            picker.tutorial_panel.bounds[11] = [340., 120., 600., 270.];
            picker.strings[21] = ascii("Silver lantern");
            picker.strings[22] = ascii("Follow the winding river.");
            let titles = [ascii("Title 100091"), picker.strings[21].clone()];
            let descriptions = [ascii("Description 100091"), picker.strings[22].clone()];
            for selected in 0..2 {
                picker.activate(2 + selected);
                let surfaces = picker.tutorial_surfaces(None, false).unwrap();
                let mut list = picker.scenario_list_fonts.clone();
                for (row, title) in titles.iter().enumerate() {
                    ui::list_text(
                        &mut list,
                        &picker.scenario_list_tab,
                        title,
                        picker.tutorial_list_layout().unwrap(),
                        row,
                    )
                    .unwrap();
                }
                CampaignDescription::child(
                    &picker.scenario_list_tab,
                    &descriptions[selected],
                    picker.tutorial_panel.bounds[11],
                )
                .unwrap()
                .paint(&mut list, &picker.scenario_list_tab, 0)
                .unwrap();
                let mut heading = picker.fonts.clone();
                ui::text(
                    &mut heading,
                    &picker.tab,
                    &titles[selected],
                    picker.tutorial_panel.bounds[10],
                    true,
                    0xffffffff,
                )
                .unwrap();
                for page in 0..2 {
                    assert_eq!(surfaces[1 + page].vertices, heading[page].vertices);
                    assert_eq!(surfaces[3 + page].vertices, list[page].vertices);
                }
            }
        }

        #[test]
        fn completed_catalog_rows_outside_the_view_do_not_paint_ticks() {
            let ids = [100140, 100141, 100142, 100143];
            let mut records = catalog(&ids);
            for id in ids {
                records.set_level_info(id as u32, 0, [1, 0, 0]);
            }
            let mut picker = open(records);
            picker.tutorial_panel.bounds[8][3] = 127.;
            picker.tab = picker.scenario_list_tab.clone();
            picker.title_tab = picker.tab.clone();
            picker.fonts = vec![Surface::solid(), Surface::solid()];
            picker.scenario_list_fonts = picker.fonts.clone();
            picker.title_fonts = picker.fonts.clone();
            picker.generic = vec![Surface::solid(); TUTORIAL_COMPLETION_TICK + 1];
            let visible = picker.tutorial_list_layout().unwrap().visible_rows();
            assert!(visible > 0 && visible < ids.len());
            assert_eq!(picker.count(), ids.len() + 2);
            let surfaces = picker.tutorial_surfaces(None, false).unwrap();
            let text_and_shapes = 1
                + picker.fonts.len()
                + picker.scenario_list_fonts.len()
                + picker.title_fonts.len();
            assert_eq!(surfaces.len() - text_and_shapes, visible);
        }

        #[test]
        fn duplicate_ids_preserve_each_rows_title_and_pending_state() {
            let mut records = Catalog::default();
            for (directory, title, description) in [
                ("amber", "Amber sail", "First invented lesson."),
                ("blue", "Blue oar", "Second invented lesson."),
            ] {
                records
                    .register(
                        Registration {
                            id: 100161,
                            directory: directory.as_bytes().to_vec(),
                            labels: Labels::Literal {
                                title: title.as_bytes().to_vec(),
                                description: description.as_bytes().to_vec(),
                            },
                            checksum: 0,
                        },
                        false,
                        true,
                    )
                    .unwrap();
            }
            // SetLevelInfo updates only the first matching record. Native open
            // still discovers the second registration's own unfinished flags.
            records.set_level_info(100161, 0, [0, 1, 0]);
            let mut picker = open(records);
            assert_eq!(picker.tutorial_index, Some(1));
            picker.tab = picker.scenario_list_tab.clone();
            picker.title_tab = picker.tab.clone();
            picker.fonts = vec![Surface::solid(), Surface::solid()];
            picker.scenario_list_fonts = picker.fonts.clone();
            picker.title_fonts = picker.fonts.clone();
            picker.tutorial_panel.bounds[10] = [340., 97., 600., 117.];
            picker.tutorial_panel.bounds[11] = [340., 120., 600., 270.];
            let surfaces = picker.tutorial_surfaces(None, false).unwrap();
            let mut expected = picker.scenario_list_fonts.clone();
            for (row, title) in ["Amber sail", "Blue oar"].into_iter().enumerate() {
                ui::list_text(
                    &mut expected,
                    &picker.scenario_list_tab,
                    &ascii(title),
                    picker.tutorial_list_layout().unwrap(),
                    row,
                )
                .unwrap();
            }
            // Details and launch resolve the row's locator ID to the first
            // single-player record, as 49cc00 does, unlike the row captions.
            CampaignDescription::child(
                &picker.scenario_list_tab,
                &ascii("First invented lesson."),
                picker.tutorial_panel.bounds[11],
            )
            .unwrap()
            .paint(&mut expected, &picker.scenario_list_tab, 0)
            .unwrap();
            for (page, expected) in expected.iter().enumerate() {
                assert_eq!(surfaces[3 + page].vertices, expected.vertices);
            }
            picker.activate(0);
            assert!(matches!(
                picker.request.unwrap().preview,
                Preview::Scenario(100161)
            ));
        }

        #[test]
        fn open_and_reload_preselect_first_unfinished_registered_row() {
            let scratch = Scratch::new();
            let mut records = catalog(&[100099, 100044, 100033]);
            records.set_level_info(100099, 0, [0, 1, 0]);
            records.set_level_info(100044, 0, [1, 0, 0]);
            crate::campaign_store::save_progress(&records, &scratch.profile()).unwrap();
            let mut picker = open(records);
            picker.profile_path = Some(scratch.profile());
            assert_eq!(picker.tutorial_index, Some(2));
            picker.activate(2);
            picker.reload_progress().unwrap();
            assert_eq!(picker.tutorial_index, Some(2));
            assert_eq!(
                tutorial_tick_rows(picker.catalog.as_ref()).collect::<Vec<_>>(),
                [1]
            );
            picker.activate(0);
            assert!(matches!(
                picker.request.take().unwrap().preview,
                Preview::Scenario(100033)
            ));
            let mut records = picker.catalog.take().unwrap();
            records.set_level_info(100033, 0, [0, 0, 1]);
            picker.open_tutorial("Player", records, scratch.profile());
            assert!(!picker.keyboard_enabled(0));
            picker.activate(0);
            assert!(picker.request.is_none());
        }
    }

    #[test]
    fn participant_back_reopens_campaign_picker() {
        let scratch = Scratch::new();
        let catalog = catalog(&[200021, 200022]);
        let mut panel = panel();
        panel.scripts_root = scratch.scripts(&catalog, HUMAN_ONLY);
        panel.open(false, "Player", catalog, scratch.profile());
        panel.activate(6); // choose the second registered scenario
        panel.activate(4); // Hard
        panel.activate(0); // participant setup
        assert!(panel.character_screen);
        assert_eq!(panel.scenario_id, Some(200022));
        assert_eq!(panel.difficulty, 2);
        panel.activate(1); // same Back action used by the window
        assert!(panel.visible && !panel.character_screen);
        assert_eq!(panel.difficulty, 0);
        assert_eq!(panel.scenario_id, Some(200021));
        assert!(panel.roster.is_none());
        panel.activate(0);
        panel.activate(0);
        let request = panel.request.take().unwrap();
        assert!(matches!(request.preview, Preview::Scenario(200021)));
        assert!(matches!(request.difficulty, Difficulty::Easy));
    }

    #[test]
    fn participant_back_reopens_custom_picker() {
        let scratch = Scratch::new();
        let mut panel = custom_panel(&scratch);
        panel.activate(12); // first level below the group header
        panel.activate(4); // Hard
        panel.activate(0);
        assert!(panel.character_screen);
        panel.activate(1);
        assert!(panel.visible && !panel.character_screen);
        assert_eq!(panel.difficulty, 0);
        let custom = panel.custom.as_ref().unwrap();
        assert_eq!(custom.selected, None); // fresh picker attempts the header
        assert!(custom.roster.is_none());
        assert_eq!(custom.first, 0);
        assert!(!panel.keyboard_enabled(0));
    }

    #[test]
    fn campaign_overflow_scrollbar_reaches_and_launches_last_registration() {
        let scratch = Scratch::new();
        let ids: Vec<_> = (200020..200060).collect();
        let catalog = catalog(&ids);
        let mut panel = custom_panel(&scratch);
        panel.scripts_root = scratch.scripts(&catalog, HUMAN_ONLY);
        panel.open(false, "Player", catalog.clone(), scratch.profile());
        panel.scenario.bounds[24] = [334., 202., 400., 214.];
        assert!(panel.scenario_description_limit() > 0);
        let rows = panel.scenario_list_layout().unwrap().visible_rows();
        assert!(rows < ids.len());
        let base = 5 + ids.len();
        let down = [310., 438.];
        assert_eq!(panel.hit(down), Some(base + 4));
        let mut input = crate::menu::PickerInput::default();
        assert!(held_sample(&mut panel, &mut input, down, false));
        assert_eq!(panel.hit([80., 105.]), Some(6));
        for _ in 0..10 {
            assert!(!held_sample(&mut panel, &mut input, down, true));
        }
        assert!(held_sample(&mut panel, &mut input, down, true));
        assert_eq!(panel.hit([80., 105.]), Some(7));
        for _ in 0..3 {
            assert!(!held_sample(&mut panel, &mut input, [596., 388.], true));
        }
        assert_eq!(panel.hit([80., 105.]), Some(7));
        input.cancel();
        assert!(panel.is_scroll_track(Some(base + 5)));
        assert!(panel.drag_track(Some(base + 5), [310., 429.]));
        assert_eq!(panel.scenario_first, ids.len() - rows + 1);
        assert_eq!(panel.hit([80., 105. + (rows - 1) as f32 * 12.]), None);
        let last_point = [80., 105. + (rows - 2) as f32 * 12.];
        assert!(held_sample(&mut panel, &mut input, last_point, true));
        assert_eq!(panel.scenario_id, Some(200059));
        input.cancel();
        panel.pointer([80., 105.]);
        panel.scroll(-1);
        assert_eq!(panel.hit([80., 105.]), Some(5 + ids.len() - rows));
        panel.activate(0);
        assert!(panel.character_screen);
        panel.activate(0);
        assert!(matches!(
            panel.request.take().unwrap().preview,
            Preview::Scenario(200059)
        ));
        panel.open(false, "Player", catalog, scratch.profile());
        assert_eq!(panel.hit([80., 105.]), Some(5));
    }

    fn held_sample(
        panel: &mut SinglePlayer,
        input: &mut crate::menu::PickerInput,
        p: [f32; 2],
        service: bool,
    ) -> bool {
        panel.pointer(p);
        let target = panel
            .hit(p)
            .and_then(|i| panel.held_control(i).map(|kind| ((7, i), kind)));
        let pulse = input.sample_target(target, service, !service);
        if let Some((_, i)) = pulse {
            panel.activate(i);
        }
        pulse.is_some()
    }

    #[test]
    #[ignore = "requires original menu assets; CPU pointer routing only"]
    fn picker_menu_pointer_hold_drag_reentry_release_and_tracks() {
        let scratch = Scratch::new();
        fs::write(
            scratch.0.join("profiles.txt"),
            format!(
                "OpenMT2001 profiles 1\n0\n{}\n",
                (0..12)
                    .map(|i| format!("Player{i}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
        )
        .unwrap();
        let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
        let directory = read("ARCHIVE_DIR");
        let archive = read("ARCHIVE_BIN");
        let executable = read("EXE");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let parameter = openmt2001::fixtures::path("PARAMETERS");
        let exe = openmt2001::fixtures::path("EXE");
        let mut menu = crate::menu::Menu::new(
            crate::menu::Assets::load(
                &index,
                &archive,
                parameter.parent().unwrap().parent().unwrap(),
                &exe.parent()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .join("US/language/usa"),
                &openmt2001::fixtures::path("SCRIPTS"),
                scratch.0.clone(),
                scratch.0.join("saves"),
                &executable,
            )
            .unwrap(),
        );
        let tick = |menu: &mut crate::menu::Menu| menu.desktop_ui_event1(Default::default(), true);
        menu.select(Some(0), false);
        menu.activate();
        let top_row = [210., 205.];
        assert_eq!(menu.hit(top_row), Some(4));
        let down = [448., 283.];
        menu.pointer(down);
        menu.mouse_button(true);
        assert!(menu.light_click_on_held_entry());
        assert_eq!(menu.hit(top_row), Some(5));
        for _ in 1..=10 {
            tick(&mut menu);
        }
        assert_eq!(menu.hit(top_row), Some(5));
        tick(&mut menu);
        assert_eq!(menu.hit(top_row), Some(6));
        assert!(!menu.light_click_on_held_entry());
        menu.pointer([-1.; 2]);
        assert!(!menu.light_click_on_held_entry());
        for _ in 0..20 {
            tick(&mut menu);
        }
        assert_eq!(menu.hit(top_row), Some(6));
        menu.pointer(down);
        assert!(!menu.light_click_on_held_entry());
        tick(&mut menu);
        assert_eq!(menu.hit(top_row), Some(7));
        menu.mouse_button(false);
        assert_eq!(menu.hit(top_row), Some(7));
        menu.pointer([448., 240.]);
        menu.mouse_button(true);
        tick(&mut menu); // first held sample captures the track
        menu.pointer(down);
        tick(&mut menu); // retained track samples the moved pointer
        assert!(!menu.light_click_on_held_entry()); // track still owns this drag
        assert_eq!(menu.hit(top_row), Some(9));
        menu.mouse_button(false);
        assert_eq!(menu.hit(top_row), Some(9));
        menu.select(Some(3), false);
        menu.activate(); // close Player Selection

        menu.single = custom_panel(&scratch);
        menu.single
            .custom
            .as_mut()
            .unwrap()
            .rows
            .extend((0..40).map(|_| custom::Row::Space));
        menu.pointer([80., 117.]);
        menu.mouse_button(true);
        assert_eq!(menu.single.custom.as_ref().unwrap().selected, None);
        menu.mouse_button(false); // a complete click between services is inert
        assert_eq!(menu.single.custom.as_ref().unwrap().selected, None);
        menu.mouse_button(true);
        tick(&mut menu);
        assert_eq!(menu.single.custom.as_ref().unwrap().selected, Some(0));
        assert!(!menu.light_click_on_held_entry());
        menu.pointer([80., 129.]);
        assert_eq!(menu.single.custom.as_ref().unwrap().selected, Some(0));
        tick(&mut menu);
        assert_eq!(menu.single.custom.as_ref().unwrap().selected, Some(1));
        menu.pointer([80., 105.]); // heading cannot change the choice
        assert_eq!(menu.single.custom.as_ref().unwrap().selected, Some(1));
        menu.pointer([-1.; 2]);
        menu.mouse_button(false);
        assert_eq!(menu.single.custom.as_ref().unwrap().selected, Some(1));
        menu.pointer([310., 438.]);
        menu.mouse_button(true);
        assert!(menu.light_click_on_held_entry());
        assert_eq!(menu.single.custom.as_ref().unwrap().first, 1);
        for _ in 1..=10 {
            tick(&mut menu);
        }
        assert_eq!(menu.single.custom.as_ref().unwrap().first, 1);
        tick(&mut menu);
        assert_eq!(menu.single.custom.as_ref().unwrap().first, 2);
        menu.mouse_button(false);
        assert_eq!(menu.single.custom.as_ref().unwrap().first, 2);
        // Empty Custom radios retain their choice after leaving and releasing.
        menu.single.custom.as_mut().unwrap().rows.clear();
        menu.single.custom.as_mut().unwrap().selected = None;
        menu.single.scenario.bounds[18] = [140., 50., 160., 70.];
        menu.pointer([150., 60.]);
        menu.mouse_button(true);
        assert_eq!(menu.single.difficulty, 1);
        assert!(menu.light_click_on_held_entry());
        assert!(!menu.light_click_on_held_entry());
        menu.pointer([-1.; 2]);
        assert!(!menu.light_click_on_held_entry());
        menu.pointer([150., 60.]);
        assert!(menu.light_click_on_held_entry());
        menu.pointer([-1.; 2]);
        menu.mouse_button(false);
        assert_eq!(menu.single.difficulty, 1);

        menu.single
            .open_tutorial("Player", catalog(&[100018, 100044]), scratch.profile());
        menu.single
            .tutorial_panel
            .bounds
            .fill([700., 500., 710., 510.]);
        menu.single.tutorial_panel.bounds[8] = [32., 97., 316., 445.];
        menu.pointer([80., 105.]);
        menu.mouse_button(true);
        tick(&mut menu);
        assert_eq!(menu.single.tutorial_index, Some(0));
        menu.pointer([80., 117.]);
        assert_eq!(menu.single.tutorial_index, Some(0));
        tick(&mut menu);
        assert_eq!(menu.single.tutorial_index, Some(1));
        menu.pointer([-1.; 2]);
        menu.mouse_button(false);
        assert_eq!(menu.single.tutorial_index, Some(1));
        menu.single.tutorial_screen = false;
        menu.single.scenario_rows = vec![200001, 200003];
        menu.pointer([80., 105.]);
        menu.mouse_button(true);
        tick(&mut menu);
        assert_eq!(menu.single.scenario_id, Some(200001));
        menu.pointer([80., 117.]);
        assert_eq!(menu.single.scenario_id, Some(200001));
        tick(&mut menu);
        assert_eq!(menu.single.scenario_id, Some(200003));
        menu.pointer([-1.; 2]);
        menu.mouse_button(false);
        assert_eq!(menu.single.scenario_id, Some(200003));
        menu.single.catalog = Some(catalog(&[200001, 200003]));
        menu.single.scenario.bounds[24] = [334., 202., 400., 214.];
        menu.pointer([596., 388.]);
        menu.mouse_button(true);
        assert!(menu.light_click_on_held_entry());
        assert_eq!(menu.single.description_first, 1);
        menu.mouse_button(false);
        assert_eq!(menu.single.description_first, 1); // release adds no step
        menu.cancel_input();
        assert!(menu.single.request.is_none()); // no OK activation during these holds
    }

    #[test]
    fn held_picker_description_arrows_use_the_same_repeat_for_campaign_and_custom() {
        let scratch = Scratch::new();
        let mut panel = custom_panel(&scratch);
        panel.scenario.bounds[24] = [334., 202., 400., 214.];
        panel.activate(12);
        for custom in [true, false] {
            if !custom {
                panel.custom = None;
                panel.catalog = Some(catalog(&[200001]));
                panel.scenario_rows = vec![200001];
                panel.scenario_id = Some(200001);
            }
            panel.description_first = 0;
            assert!(panel.scenario_description_limit() > 0);
            let mut input = crate::menu::PickerInput::default();
            assert!(held_sample(&mut panel, &mut input, [596., 388.], false));
            assert_eq!(panel.description_first, 1);
            for _ in 1..=10 {
                assert!(!held_sample(&mut panel, &mut input, [596., 388.], true));
            }
            assert!(held_sample(&mut panel, &mut input, [596., 388.], true));
            assert_eq!(
                panel.description_first,
                2.min(panel.scenario_description_limit())
            );
            input.cancel();
        }
    }

    #[test]
    fn held_picker_rows_follow_the_pointer_and_radios_latch_entry() {
        let scratch = Scratch::new();
        let mut panel = custom_panel(&scratch);
        let mut input = crate::menu::PickerInput::default();
        assert!(!held_sample(&mut panel, &mut input, [80., 105.], false)); // author
        assert!(!held_sample(&mut panel, &mut input, [80., 117.], false));
        assert_eq!(panel.custom.as_ref().unwrap().selected, None);
        input.cancel(); // press/release without a phase-5 service selects nothing
        assert_eq!(panel.custom.as_ref().unwrap().selected, None);
        assert!(!held_sample(&mut panel, &mut input, [80., 117.], false));
        assert!(held_sample(&mut panel, &mut input, [80., 117.], true));
        assert_eq!(panel.custom.as_ref().unwrap().selected, Some(0));
        assert!(held_sample(&mut panel, &mut input, [80., 129.], true));
        assert_eq!(panel.custom.as_ref().unwrap().selected, Some(1));
        assert!(!held_sample(&mut panel, &mut input, [-1.; 2], true));
        input.cancel();
        assert_eq!(panel.custom.as_ref().unwrap().selected, Some(1));

        // Empty Custom still exposes all three difficulty triggers.
        panel.custom.as_mut().unwrap().rows.clear();
        panel.custom.as_mut().unwrap().selected = None;
        for (i, part) in [19, 18, 17].into_iter().enumerate() {
            panel.scenario.bounds[part] = [100. + 40. * i as f32, 50., 120. + 40. * i as f32, 70.];
        }
        assert!(held_sample(&mut panel, &mut input, [150., 60.], false));
        assert_eq!(panel.difficulty, 1);
        assert!(!held_sample(&mut panel, &mut input, [150., 60.], true));
        assert!(!held_sample(&mut panel, &mut input, [-1.; 2], true));
        assert_eq!(panel.difficulty, 1);
        assert!(held_sample(&mut panel, &mut input, [150., 60.], false)); // re-entry
        assert!(held_sample(&mut panel, &mut input, [190., 60.], false));
        assert_eq!(panel.difficulty, 2);
        input.cancel();
        assert_eq!(panel.difficulty, 2);

        panel.custom = None;
        panel.scenario_rows = vec![200001, 200003];
        for (p, id) in [([80., 105.], 200001), ([80., 117.], 200003)] {
            assert!(held_sample(&mut panel, &mut input, p, true));
            assert_eq!(panel.scenario_id, Some(id));
        }
        panel.open_tutorial("Player", catalog(&[100018, 100044]), scratch.profile());
        panel.tutorial_panel.bounds.fill([700., 500., 710., 510.]);
        panel.tutorial_panel.bounds[8] = [32., 97., 316., 445.];
        for (p, index) in [([80., 105.], 0), ([80., 117.], 1)] {
            assert!(held_sample(&mut panel, &mut input, p, true));
            assert_eq!(panel.tutorial_index, Some(index));
        }
        input.cancel();
        assert_eq!(panel.tutorial_index, Some(1));
        panel.busy = true;
        assert!(!held_sample(&mut panel, &mut input, [80., 105.], true));
        assert_eq!(panel.tutorial_index, Some(1));
    }

    impl SinglePlayer {
        pub(crate) fn campaign_extent_test_fixture() -> Self {
            let scratch = Scratch::new();
            let catalog = catalog(&(200020..200060).collect::<Vec<_>>());
            let mut panel = custom_panel(&scratch);
            panel.scripts_root = scratch.scripts(&catalog, HUMAN_ONLY);
            panel.open(false, "Player", catalog, scratch.profile());
            panel
        }
        pub(crate) fn campaign_extent_test_layout(&self) -> (usize, usize, usize) {
            (
                self.scenario_first,
                self.scenario_rows.len(),
                self.scenario_list_layout().unwrap().visible_rows(),
            )
        }
        pub(crate) fn campaign_extent_test_rows(&mut self, rows: usize) {
            self.scenario_rows.truncate(rows);
        }
        pub(crate) fn held_overflow_test_fixture() -> Self {
            let scratch = Scratch::new();
            let mut panel = custom_panel(&scratch);
            panel
                .custom
                .as_mut()
                .unwrap()
                .rows
                .extend((0..40).map(|_| custom::Row::Space));
            panel
        }
        pub(crate) fn held_overflow_test_position(&self) -> usize {
            self.custom.as_ref().unwrap().first
        }
    }

    #[test]
    fn held_custom_overflow_arrows_keep_the_captured_direction_and_counter() {
        let scratch = Scratch::new();
        let mut panel = custom_panel(&scratch);
        let custom = panel.custom.as_mut().unwrap();
        custom.rows.extend((0..40).map(|_| custom::Row::Space));
        let maximum = panel.custom_list_limit();
        assert!(maximum > 3);
        let mut input = crate::menu::PickerInput::default();
        let down = [310., 438.];
        let up = [310., 104.];
        assert!(held_sample(&mut panel, &mut input, down, false));
        assert_eq!(panel.custom.as_ref().unwrap().first, 1);
        for _ in 1..=10 {
            assert!(!held_sample(&mut panel, &mut input, down, true));
        }
        assert_eq!(panel.custom.as_ref().unwrap().first, 1);
        assert!(!held_sample(&mut panel, &mut input, [-1.; 2], true));
        assert!(!held_sample(&mut panel, &mut input, up, false));
        assert_eq!(panel.custom.as_ref().unwrap().first, 1);
        assert!(held_sample(&mut panel, &mut input, up, true));
        assert_eq!(panel.custom.as_ref().unwrap().first, 2);
        assert!(!held_sample(&mut panel, &mut input, down, false));
        assert!(held_sample(&mut panel, &mut input, down, true));
        assert_eq!(panel.custom.as_ref().unwrap().first, 3);
        for _ in 0..100 {
            held_sample(&mut panel, &mut input, down, true);
        }
        assert_eq!(panel.custom.as_ref().unwrap().first, maximum);
        input.cancel();
        assert!(held_sample(&mut panel, &mut input, up, false));
        assert_eq!(panel.custom.as_ref().unwrap().first, maximum - 1);
    }

    #[test]
    fn campaign_difficulty_cursor_is_hand_for_each_radio_including_selected() {
        let mut panel = panel();
        panel.visible = true;
        panel.scenario.bounds.fill([700., 500., 710., 510.]);
        for (i, part) in [19, 18, 17].into_iter().enumerate() {
            panel.scenario.bounds[part] =
                [100. + i as f32 * 40., 100., 120. + i as f32 * 40., 120.];
        }
        for difficulty in 0..3 {
            panel.difficulty = difficulty;
            for radio in 0..3 {
                let point = [110. + radio as f32 * 40., 110.];
                assert_eq!(panel.hit(point), Some(2 + radio));
                assert_eq!(
                    crate::cursor::control_kind(panel.enabled_cursor_hover(point)),
                    3
                );
                panel.busy = true;
                assert_eq!(
                    crate::cursor::control_kind(panel.enabled_cursor_hover(point)),
                    0
                );
                panel.busy = false;
            }
        }
        assert_eq!(
            crate::cursor::control_kind(panel.enabled_cursor_hover([400., 100.])),
            0
        );
        panel.visible = false;
        assert!(!panel.enabled_cursor_hover([110., 110.]));
    }

    fn tutorial_test_font() -> Vec<u8> {
        let mut tab = vec![0; 4 + 96 * 44];
        tab[..4].copy_from_slice(&96u32.to_le_bytes());
        for glyph in 0..96 {
            let at = 4 + glyph * 44;
            tab[at + 32..at + 36].copy_from_slice(&7i32.to_le_bytes());
            tab[at + 36..at + 40].copy_from_slice(&10i32.to_le_bytes());
            tab[at + 40..at + 44].copy_from_slice(&3i32.to_le_bytes());
        }
        // Unequal advances put the expected first line between264 and280
        // units, exposing an incorrectly reserved16-unit scrollbar strip.
        let at = 4 + usize::from(b'a' - 32) * 44;
        tab[at + 32..at + 36].copy_from_slice(&11i32.to_le_bytes());
        // A descender extends below W's row advance, as g/p/y do.
        let at = 4 + usize::from(b'g' - 32) * 44;
        tab[at + 40..at + 44].copy_from_slice(&5i32.to_le_bytes());
        tab
    }

    #[test]
    fn tutorial_button_captions_center_the_glyph_extent_inside_each_button() {
        let mut panel = panel();
        let mut tab = tutorial_test_font();
        // Style 9 measures the caption's height + offset (13), not W (18)
        // or the hardcoded 14-unit line box used by older menu painters.
        let w_height = 4 + usize::from(b'W' - 32) * 44 + 36;
        tab[w_height..w_height + 4].copy_from_slice(&18i32.to_le_bytes());
        panel.tab = tab.clone();
        panel.title_tab = tab.clone();
        panel.scenario_list_tab = tab;
        panel.fonts = vec![Surface::solid(), Surface::solid()];
        panel.title_fonts = panel.fonts.clone();
        panel.scenario_list_fonts = panel.fonts.clone();
        panel.strings.resize(0x900, vec![]);
        panel.strings[1435] = ascii("Ok");
        panel.strings[1439] = ascii("Fern");
        for part in [12, 13] {
            panel.tutorial_panel.bounds[part] = [30.75, 413.25, 130.75, 449.25];
        }
        for selected in [None, Some(0), Some(1)] {
            for pressed in [false, true] {
                let surfaces = panel.tutorial_surfaces(selected, pressed).unwrap();
                let vertices = &surfaces[1].vertices;
                assert_eq!(vertices.len(), (2 + 4) * 6);
                for caption in [&vertices[..12], &vertices[12..]] {
                    let top = caption.iter().map(|v| v[1]).fold(f32::INFINITY, f32::min);
                    let bottom = caption
                        .iter()
                        .map(|v| v[1])
                        .fold(f32::NEG_INFINITY, f32::max);
                    // Truncated widget top + truncated centering offset,
                    // then the font's 3-unit rise and renderer half pixel.
                    assert_eq!((top, bottom), (426.5, 436.5));
                    assert!(((top + bottom) * 0.5 - (413.25 + 449.25) * 0.5).abs() < 1.);
                }
            }
        }
    }

    fn custom_panel(scratch: &Scratch) -> SinglePlayer {
        let mut panel = panel();
        panel.scenario.bounds.fill([700., 500., 710., 510.]);
        panel.scenario.bounds[8] = [32., 97., 316., 445.];
        panel.scenario.bounds[24] = [334.33594, 201.953, 604.44995, 396.0419];
        panel.scenario.bounds[26] = [500., 450., 600., 475.];
        panel.scenario_list_tab = tutorial_test_font();
        panel.scenario_list_fonts = vec![Surface::solid(), Surface::solid()];
        panel.strings[0x66e] = ascii("Nothing picked so far");
        let mut catalog = Catalog::default();
        for id in [500000, 500001] {
            catalog
                .register(
                    Registration {
                        id,
                        directory: format!("custom/author/level{id}").into_bytes(),
                        labels: Labels::Literal {
                            title: b"Custom level".to_vec(),
                            description: b"AA BB CC DD".to_vec(),
                        },
                        checksum: 0,
                    },
                    false,
                    true,
                )
                .unwrap();
        }
        let scripts = scratch.scripts(&catalog, HUMAN_ONLY);
        panel.open_custom("Player", catalog, scratch.profile(), scripts);
        panel
    }

    #[test]
    fn custom_entry_keeps_details_empty_and_ok_disabled_until_level_click() {
        let scratch = Scratch::new();
        let mut panel = custom_panel(&scratch);
        assert!(!panel.busy);
        assert_eq!(panel.custom.as_ref().unwrap().selected, None);
        assert_eq!(
            panel.scenario_record_text(true),
            ascii("Nothing picked so far")
        );
        assert!(panel.scenario_record_text(false).is_empty());
        assert_eq!(panel.scenario_description_limit(), 0);
        assert!(!panel.keyboard_enabled(0));
        assert!(!panel.generic_click_enabled(0));
        assert_eq!(panel.hit([550., 460.]), None);
        panel.activate(2); // Difficulty is still usable with no selection.
        assert!(panel.message.is_none());
        assert!(!panel.keyboard_enabled(11));
        assert_eq!(panel.hit([80., 105.]), None); // author header
        assert_eq!(panel.hit([310., 117.]), None); // reserved scrollbar strip
        panel.activate(11);
        assert_eq!(panel.custom.as_ref().unwrap().selected, None);
        let row = panel.hit([80., 117.]).unwrap();
        assert_eq!(row, 12);
        panel.activate(row);
        assert_eq!(panel.custom.as_ref().unwrap().selected, Some(0));
        assert_eq!(panel.scenario_record_text(true), ascii("Custom level"));
        assert!(!panel.scenario_record_text(false).is_empty());
        assert!(panel.keyboard_enabled(0));
        assert_eq!(panel.hit([550., 460.]), Some(0));
        // A progressed profile preserves the original grouped-row attempt:
        // uncompleted level ordinal1 targets grouped row1 (completed level0).
        let mut catalog = panel.catalog.take().unwrap();
        catalog.levels[0].bytes[0x874] = 1;
        panel.open_custom(
            "Player",
            catalog,
            scratch.profile(),
            scratch.0.join("scripts"),
        );
        assert_eq!(panel.custom.as_ref().unwrap().selected, Some(0));
        let mut catalog = panel.catalog.take().unwrap();
        catalog.levels[1].bytes[0x874] = 1;
        panel.open_custom(
            "Player",
            catalog,
            scratch.profile(),
            scratch.0.join("scripts"),
        );
        assert_eq!(panel.custom.as_ref().unwrap().selected, None);
        assert!(!panel.keyboard_enabled(0));
    }

    #[test]
    fn custom_bands_keep_headers_green_and_hover_only_level_rows() {
        let scratch = Scratch::new();
        let mut panel = custom_panel(&scratch);
        let draw = |panel: &SinglePlayer, hover| {
            let mut shapes = Surface::solid();
            let mut fonts = panel.scenario_list_fonts.clone();
            panel
                .custom_list_draw(&mut shapes, &mut fonts, hover)
                .unwrap();
            shapes
        };
        let mut shapes = Surface::solid();
        let mut fonts = panel.scenario_list_fonts.clone();
        panel
            .custom_list_draw(&mut shapes, &mut fonts, None)
            .unwrap();
        assert_eq!(
            fonts[0].vertices[0][3..6],
            [58. / 255., 253. / 255., 135. / 255.]
        );
        let mut header = Surface::solid();
        header.rect([35., 102., 297., 112.], [0xff01762f; 4]);
        for hover in [None, Some(11)] {
            let shapes = draw(&panel, hover);
            assert_eq!(shapes.vertices, header.vertices);
            assert_eq!(shapes.alpha, header.alpha);
        }
        let mut expected = header.clone();
        expected.rect(
            [35., 113., 299., 124.],
            [openmt2001::frontend_list::hover_color(0); 4],
        );
        let shapes = draw(&panel, Some(12));
        assert_eq!(shapes.vertices, expected.vertices);
        assert_eq!(shapes.alpha, expected.alpha);
        panel.activate(12);
        expected = header.clone();
        expected.rect(
            [35., 113., 299., 124.],
            [openmt2001::frontend_list::SELECTED_COLOR; 4],
        );
        let shapes = draw(&panel, Some(11));
        assert_eq!(shapes.vertices, expected.vertices);
        assert_eq!(shapes.alpha, expected.alpha);
        // Hover identity remains absolute after scrolling, geometry is viewport-relative.
        panel.custom.as_mut().unwrap().first = 1;
        let shapes = draw(&panel, Some(13));
        let mut expected = Surface::solid();
        expected.rect(
            [35., 101., 299., 112.],
            [openmt2001::frontend_list::SELECTED_COLOR; 4],
        );
        expected.rect(
            [35., 113., 299., 124.],
            [openmt2001::frontend_list::hover_color(0); 4],
        );
        assert_eq!(shapes.vertices, expected.vertices);
        assert_eq!(shapes.alpha, expected.alpha);
    }

    #[test]
    fn custom_description_uses_native_gap_strip_insets_and_scroll_capacity() {
        let scratch = Scratch::new();
        let mut panel = custom_panel(&scratch);
        panel.activate(12);
        // Four seven-unit glyphs, native gap -1; the first two words fit
        // only with the original advances, despite strip16 and insets3+3.
        panel.scenario.bounds[24] = [10., 20., 66., 44.];
        let layout = panel.campaign_description().unwrap();
        assert_eq!(layout.child, [10., 20., 50., 44.]);
        assert_eq!(layout.origin, [15., 23.]);
        assert_eq!(
            layout.rows().collect::<Vec<_>>(),
            [ascii("AA BB"), ascii("CC DD")]
        );
        assert_eq!(layout.visible, 2);
        assert_eq!(panel.scenario_description_limit(), 0);
        panel.scenario.bounds[24][3] = 32.;
        assert_eq!(panel.scenario_description_limit(), 1);
        let mut pages = panel.scenario_list_fonts.clone();
        panel
            .campaign_description()
            .unwrap()
            .paint(&mut pages, &panel.scenario_list_tab, 1)
            .unwrap();
        let mut expected = panel.scenario_list_fonts.clone();
        ui::text(
            &mut expected,
            &panel.scenario_list_tab,
            &ascii("CC DD"),
            [15., 23., 50., 32.],
            false,
            0xffffffff,
        )
        .unwrap();
        assert_eq!(pages[0].vertices, expected[0].vertices);
        assert_eq!(pages[1].vertices, expected[1].vertices);
    }

    #[test]
    fn tutorial_layout_draws_shared_rows_descenders_colours_and_two_description_lines() {
        let mut panel = panel();
        let tab = tutorial_test_font();
        panel.tab = tab.clone();
        panel.title_tab = tab.clone();
        panel.scenario_list_tab = tab;
        panel.fonts = vec![Surface::solid(), Surface::solid()];
        panel.title_fonts = panel.fonts.clone();
        panel.scenario_list_fonts = panel.fonts.clone();
        panel.strings.resize(0x900, vec![]);
        // Fractional mesh-style edges expose the native origin truncation.
        panel.tutorial_panel.bounds[8] = [172., 90.75, 459., 265.];
        panel.tutorial_panel.bounds[11] = [172.25, 296., 459., 404.5];
        panel.tutorial_panel.bounds[12] = [500., 450., 600., 475.];
        panel.tutorial_panel.bounds[13] = [400., 450., 490., 475.];
        panel.tutorial_screen = true;
        panel.tutorial_index = Some(0);
        for tutorial in crate::scenarios::TUTORIALS {
            panel.strings[level_labels(tutorial.id).unwrap().0] = ascii("Tg");
        }
        let description =
            ascii("Count every red lantern beside purple old wharfs, and then rest so.");
        let description_id = level_labels(crate::scenarios::TUTORIALS[0].id).unwrap().1;
        panel.strings[description_id] = description.clone();
        let layout = panel.tutorial_list_layout().unwrap();
        assert_eq!(layout.text_bounds(0), [172., 93., 459., 265.]);
        assert_eq!(layout.highlight(0), [175., 94.75, 458., 105.75]);
        assert_eq!(layout.highlight(1), [175., 106.75, 458., 117.75]);
        assert_eq!(panel.hit([180., 106.5]), Some(3));
        let rich = CampaignDescription::child(
            &panel.scenario_list_tab,
            &description,
            panel.tutorial_panel.bounds[11],
        )
        .unwrap();
        assert_eq!((rich.child[2] - rich.child[0] - 6.).trunc(), 280.); // 448 screen px
        assert_eq!(
            rich.rows().collect::<Vec<_>>(),
            [
                ascii("Count every red lantern beside purple old"),
                ascii("wharfs, and then rest so."),
            ]
        );
        let surfaces = panel.tutorial_surfaces(Some(3), false).unwrap();
        let shapes = &surfaces[0];
        let bars = shapes.vertices.as_chunks::<6>().0;
        for (bounds, color) in [
            (
                [175., 94.75, 458., 105.75],
                openmt2001::frontend_list::SELECTED_COLOR,
            ),
            (
                [175., 106.75, 458., 117.75],
                openmt2001::frontend_list::HOVER_COLOR,
            ),
        ] {
            let mut expected = Surface::solid();
            expected.rect(bounds, [color; 4]);
            assert!(bars.iter().any(|quad| quad.as_slice() == expected.vertices));
        }
        // Production Tutorial font surfaces, after shapes and the two caption pages.
        let quads = surfaces[3].vertices.as_chunks::<6>().0;
        assert_eq!(quads[0][0][0], 176.5); // inset3 + style0 inset2 - half pixel
        assert_eq!(
            quads[1]
                .iter()
                .map(|v| v[1])
                .fold(f32::NEG_INFINITY, f32::max),
            107.5
        );
        assert_eq!(quads[2][0][1] - quads[0][0][1], 12.);
        let top = quads[0].iter().map(|v| v[1]).fold(f32::INFINITY, f32::min);
        assert!((top * 1.6 - 152.8).abs() < 0.01);
        let mut painted = vec![Surface::solid(), Surface::solid()];
        rich.paint(&mut painted, &panel.scenario_list_tab, 0)
            .unwrap();
        let first_line_len = rich.rows().next().unwrap().len();
        let q = painted[0].vertices.as_chunks::<6>().0;
        assert_eq!(q[first_line_len][0][1] - q[0][0][1], 12.);
        panel.description_first = 99;
        panel.scroll(1);
        assert_eq!(panel.description_first, 0);
    }

    #[test]
    fn lobby_campaign_frame_uses_select_region_under_backing_and_slot_interiors() {
        let mut panel = panel();
        panel.visible = true;
        panel.character_screen = true;
        let b = &mut panel.character_panel.bounds;
        b[8] = [10., 80., 610., 260.];
        b[23] = [20., 90., 108., 254.];
        for slot in 0..6 {
            let x = 20. + slot as f32 * 96.;
            b[34 - slot] = [x + 3., 93., x + 85., 109.];
            b[15 + slot] = [x + 3., 194., x + 85., 251.];
        }
        for phase in 0..33 {
            let mut shapes = Surface::solid();
            panel.character_slot_backgrounds(&mut shapes);
            assert_eq!(shapes.vertices.len(), 23 * 6);
            let quads = shapes.vertices.as_chunks::<6>().0;
            assert_eq!(quads[0][0][..2], [20., 90.]);
            assert_eq!(quads[0][2][..2], [108., 254.]);
            assert_eq!(quads[0][0][3..6], [0., 1., 0.]);
            assert_eq!(shapes.alpha[0], 255 - ((phase * 8) & 255) as u8);
            assert_eq!(&shapes.alpha[6..12], &[0xbb; 6]);
            // All six name bars and lower rows cover the marker completely.
            for quad in &quads[7..19] {
                assert!(quad.iter().all(|v| v[3..6] == [0., 10. / 255., 75. / 255.]));
            }
            assert!(shapes.alpha[42..].iter().all(|&alpha| alpha == 255));
            assert!(panel.advance_highlight());
        }
        panel.character_screen = false;
        assert!(!panel.advance_highlight());
    }

    #[test]
    fn character_selection_backings_match_original_colors_and_layer_order() {
        let mut panel = panel();
        for (part, bounds) in panel.character_panel.bounds.iter_mut().enumerate() {
            let x = part as f32 * 10.;
            *bounds = [x, 20., x + 8., 40.];
        }
        let mut shapes = Surface::solid();
        panel.character_slot_backgrounds(&mut shapes);
        let mut expected: Vec<(usize, [u32; 4])> =
            vec![(8, [0xbb000a28; 4]), (62, [0xbb000a28; 4])];
        for part in [22, 68, 61] {
            expected.push((part, [0xff909090, 0xff909090, 0x7f909090, 0x7f909090]));
        }
        expected.push((68, [0xff000a4b; 4]));
        for slot in 0..6 {
            expected.push((34 - slot, [0xff000a4b; 4]));
            expected.push((15 + slot, [0xff000a4b; 4]));
        }
        for part in [63, 64] {
            expected.push((part, [0xff01762f; 4]));
        }
        for part in [65, 66] {
            expected.push((part, [0xff1b254b; 4]));
        }
        assert_eq!(shapes.vertices.len(), (1 + expected.len()) * 6);
        for (quad, (part, colors)) in expected.into_iter().enumerate() {
            let [l, t, r, b] = panel.character_panel.bounds[part];
            for (vertex, (point, color)) in [
                ([l, t], colors[0]),
                ([l, b], colors[1]),
                ([r, b], colors[2]),
                ([l, t], colors[0]),
                ([r, b], colors[2]),
                ([r, t], colors[3]),
            ]
            .into_iter()
            .enumerate()
            {
                let index = (quad + 1) * 6 + vertex;
                assert_eq!(shapes.vertices[index][..2], point, "part {part}");
                assert_eq!(
                    shapes.vertices[index][3..6],
                    [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.),
                    "part {part}"
                );
                assert_eq!(shapes.alpha[index], (color >> 24) as u8, "part {part}");
            }
        }
    }
    #[test]
    fn singleplayer_text_style_campaign_slots_use_small_font_and_lobby_alignment() {
        let mut panel = panel();
        // Generic heading fonts remain absent: every slot must use its own
        // small font, including the active profile and all five closed slots.
        panel.slot_tab = ui::synthetic_text_font(5, 8);
        panel.slot_fonts = vec![Surface::solid(); 2];
        panel.name = b"Player".to_vec();
        panel.strings[0x6db] = ascii("Sealed");
        for slot in 0..6 {
            panel.character_panel.bounds[34 - slot] =
                [10., 20. + slot as f32 * 40., 90., 32. + slot as f32 * 40.];
        }
        let pages = panel.slot_labels().unwrap();
        assert!(pages[1].vertices.is_empty());
        assert_eq!(pages[0].vertices.len(), 6 * 6 * 6);
        for (slot, label) in pages[0].vertices.as_chunks::<36>().0.iter().enumerate() {
            let bounds = panel.character_panel.bounds[34 - slot];
            let text = if slot == 0 {
                ascii("Player")
            } else {
                ascii("Sealed")
            };
            let mut expected = vec![Surface::solid(); 2];
            ui::text_widget_style3(&mut expected, &panel.slot_tab, &text, bounds, 0xffffffff)
                .unwrap();
            assert_eq!(label.as_slice(), expected[0].vertices);
            assert_eq!(label[0][0], 11.5);
            assert_eq!(label[1][0] - label[0][0], 5.);
            assert_eq!(label[0][1] - label[2][1], 8.);
        }
    }

    #[test]
    fn singleplayer_text_style_difficulty_rows_keep_style3_centering_and_pitch() {
        let mut panel = panel();
        panel.tab = ui::synthetic_text_font(7, 11);
        for glyph in 0..95 {
            let at = 4 + glyph * 44 + 40;
            panel.tab[at..at + 4].copy_from_slice(&3i32.to_le_bytes());
        }
        panel.strings.resize(0x755, vec![]);
        for (i, top) in [121.122, 140.052, 158.993].into_iter().enumerate() {
            panel.strings[0x754 - i] = vec![33];
            panel.scenario.bounds[16 - i] = [378.698, top, 603.254, top + 18.];
        }
        let mut pages = vec![Surface::solid(); 2];
        panel.scenario_difficulty_labels(&mut pages).unwrap();
        let rows = pages[0].vertices.as_chunks::<6>().0;
        assert_eq!(rows.len(), 3);
        // 4406a0: top truncation + (18 - W height 11) / 2 + rise 3.
        for (row, top) in rows.iter().zip([126.5, 145.5, 163.5]) {
            assert_eq!(&row[2][..2], &[386.5, top]);
        }
        assert_eq!(rows[1][2][1] - rows[0][2][1], 19.);
        assert_eq!(rows[2][2][1] - rows[1][2][1], 18.);
        assert!(pages[1].vertices.is_empty());
    }

    #[test]
    fn native_flags_preserve_registration_order_and_real_ids() {
        let mut catalog = catalog(&[200901, 300001, 200003, 100000, 500001, 200902, 200900]);
        catalog.levels[5].bytes[0x86c..0x870].fill(0); // locked
        // Nonzero native fields are truthy, not limited to the value one.
        catalog.levels[0].bytes[1] = 7;
        catalog.levels[0].bytes[0x86c..0x870].copy_from_slice(&256u32.to_le_bytes());
        catalog.levels[3].bytes[0x85c] = 2;
        catalog.levels[4].bytes[2] = 2;
        assert_eq!(scenario_rows_for(&catalog), [200901, 200003, 200900]);
    }

    #[test]
    fn saved_profile_selects_first_entirely_unfinished_row_on_easy() {
        let scratch = Scratch::new();
        let ids = [300001, 200901, 100000, 200003, 200902, 200900, 200903];
        let mut saved = catalog(&ids);
        for (id, completed) in [
            (200901, [0, 1, 0]),
            (200003, [0, 0, 2]),
            (200902, [1, 0, 0]),
        ] {
            saved.set_level_info(id, 1, completed);
        }
        crate::campaign_store::save_progress(&saved, &scratch.profile()).unwrap();
        let mut loaded = catalog(&ids);
        crate::campaign_store::load_progress(&mut loaded, &scratch.profile()).unwrap();
        loaded.difficulty = 2;
        let mut picker = panel();
        picker.scripts_root = scratch.scripts(&loaded, HUMAN_ONLY);
        picker.open(false, "Player", loaded, scratch.profile());
        assert!(!picker.busy && picker.message.is_none());
        assert_eq!(
            picker.scenario_rows,
            [200901, 200003, 200902, 200900, 200903]
        );
        assert_eq!(picker.scenario_id, Some(200900));
        assert_eq!(picker.difficulty, 0);
        assert_eq!(picker.catalog.as_ref().unwrap().difficulty, 0);
        assert!(picker.keyboard_enabled(0));
        picker.activate(0);
        assert!(picker.character_screen);
        picker.activate(0);
        let setup = picker.request.unwrap();
        assert!(matches!(setup.preview, Preview::Scenario(200900)));
        assert!(matches!(setup.difficulty, Difficulty::Easy));
    }

    #[test]
    fn all_completed_or_empty_leaves_no_selection_and_disables_confirmation() {
        let scratch = Scratch::new();
        let mut completed = catalog(&[200003, 200900, 200901]);
        for (id, flags) in [
            (200003, [1, 0, 0]),
            (200900, [0, 1, 0]),
            (200901, [0, 0, 1]),
        ] {
            completed.set_level_info(id, 1, flags);
        }
        let mut picker = panel();
        picker.strings[0x66e] = ascii("Chapter particulars");
        picker.scripts_root = scratch.scripts(&completed, HUMAN_ONLY);
        for catalog in [completed, Catalog::default()] {
            picker.open(false, "Player", catalog, scratch.profile());
            assert_eq!(picker.scenario_id, None);
            assert!(!picker.keyboard_enabled(0));
            assert!(!picker.generic_click_enabled(0));
            assert!(picker.keyboard_enabled(1));
            assert_eq!(
                picker.scenario_record_text(true),
                ascii("Chapter particulars")
            );
            assert!(picker.scenario_record_text(false).is_empty());
            picker.activate(0);
            assert!(!picker.character_screen);
            assert!(picker.request.is_none());
            if let Some(&id) = picker.scenario_rows.first() {
                // Completed rows remain available for an explicit replay.
                picker.activate(5);
                assert_eq!(picker.scenario_id, Some(id));
                assert!(picker.keyboard_enabled(0));
                picker.activate(0);
                assert!(picker.character_screen);
            }
        }
    }

    #[test]
    fn displayed_non_builtin_registration_reaches_participant_setup_with_own_labels_and_id() {
        let scratch = Scratch::new();
        for labels in [
            Labels::Literal {
                title: b"New scenario".to_vec(),
                description: b"New description".to_vec(),
            },
            Labels::Localized {
                title: 17,
                description: 18,
            },
        ] {
            let mut catalog = catalog(&[200003]);
            // Register both forms through the real registration path.
            catalog
                .register(
                    Registration {
                        id: 200900,
                        directory: b"extra".to_vec(),
                        labels,
                        checksum: 0,
                    },
                    false,
                    true,
                )
                .unwrap();
            catalog.unlock(200900);
            assert!(!crate::scenarios::CAMPAIGN.iter().any(|s| s.id == 200900));
            let mut picker = panel();
            picker.strings[17] = ascii("New scenario");
            picker.strings[18] = ascii("New description");
            picker.scripts_root = scratch.scripts(&catalog, HUMAN_ONLY);
            picker.open(false, "Player", catalog, scratch.profile());
            assert_eq!(picker.scenario_id, Some(200003));
            picker.activate(6); // displayed second row, through real activation
            assert_eq!(picker.scenario_id, Some(200900));
            assert_eq!(picker.scenario_record_text(true), ascii("New scenario"));
            assert_eq!(picker.scenario_record_text(false), ascii("New description"));
            picker.activate(0);
            assert!(picker.character_screen && picker.message.is_none());
            assert_eq!(picker.scenario_record_text(true), ascii("New scenario"));
            picker.activate(0);
            let setup = picker.request.unwrap();
            assert!(matches!(setup.preview, Preview::Scenario(200900)));
            let text = crate::load::LevelTextCatalog::new(&setup.catalog, &picker.strings);
            assert_eq!(text.title(200900, &picker.strings), ascii("New scenario"));
            assert_eq!(
                text.description(200900, &picker.strings),
                Some(ascii("New description"))
            );
        }
    }

    /// A players.lua shaped like the shipped scenarios: slot 0 is the human,
    /// opponents depend on the difficulty.
    const SCRIPTED_OPPONENTS: &str = "Frontend.RegisterPlayer(0, HUMAN_PLAYER, HAT);
if Game.GetDifficulty() == DIFFICULTY_EASY then
    Frontend.RegisterPlayer(1, AI_PLAYER, IRON, DIFFICULTY_EASY);
else
    Frontend.RegisterPlayer(1, AI_PLAYER, IRON, DIFFICULTY_MEDIUM);
    Frontend.RegisterPlayer(3, AI_PLAYER, DOG, DIFFICULTY_HARD);
end";

    fn participants(picker: &SinglePlayer) -> Vec<(i32, Option<usize>)> {
        let roster = picker.roster().unwrap();
        (0..6)
            .map(|slot| {
                (
                    roster.records[slot].kind,
                    picker.participant_character(slot),
                )
            })
            .collect()
    }

    #[test]
    fn character_selection_shows_scripted_opponents_and_refreshes_them() {
        let scratch = Scratch::new();
        let catalog = catalog(&[200003]);
        let mut picker = panel();
        picker.scripts_root = scratch.scripts(&catalog, SCRIPTED_OPPONENTS);
        picker.characters = (0..10)
            .map(|token| Character {
                name: 0x700 + token,
                description: 0,
                color: 0,
                token: 0,
                portrait: 0,
            })
            .collect();
        picker.strings[0x6db] = ascii("Sealed");
        picker.strings[0x706] = ascii("Yarrow");
        picker.strings[0x707] = ascii("Windflower");
        picker.open(false, "Player", catalog, scratch.profile());
        assert!(
            picker.roster().is_none(),
            "the scenario list has no roster yet"
        );
        picker.activate(0);
        assert!(picker.character_screen && picker.message.is_none());
        // Easy, human token 0: slot 0 human, token 6 as the only opponent.
        let mut expected = vec![(0, Some(0)), (1, Some(6))];
        expected.extend([(-1, None); 4]);
        assert_eq!(participants(&picker), expected);
        assert_eq!(picker.opponent_label(1), ascii("Yarrow"));
        for slot in 2..6 {
            assert_eq!(picker.opponent_label(slot), ascii("Sealed"));
        }
        // The human takes token 6: the opponent moves to the next free one.
        for _ in 0..6 {
            picker.activate(3);
        }
        assert_eq!(picker.character, 6);
        assert_eq!(participants(&picker)[..2], [(0, Some(6)), (1, Some(7))]);
        assert_eq!(picker.opponent_label(1), ascii("Windflower"));
        // Leaving token 6 restores the scripted one.
        picker.activate(3);
        assert_eq!(participants(&picker)[..2], [(0, Some(7)), (1, Some(6))]);
        // Hard difficulty runs the other branch when Character Selection reopens.
        picker.activate(1);
        assert!(!picker.character_screen);
        picker.activate(4);
        picker.activate(0);
        assert!(picker.character_screen && picker.message.is_none());
        assert_eq!(
            participants(&picker),
            [
                (0, Some(7)),
                (1, Some(6)),
                (-1, None),
                (1, Some(2)),
                (-1, None),
                (-1, None)
            ]
        );
        let roster = picker.roster().unwrap();
        assert_eq!(roster.records[1].difficulty, 1);
        assert_eq!(roster.records[3].difficulty, 2);
    }

    #[test]
    fn character_selection_needs_the_scenario_players_script() {
        let scratch = Scratch::new();
        let mut picker = panel();
        picker.scripts_root = scratch.0.join("scripts");
        fs::create_dir_all(&picker.scripts_root).unwrap();
        picker.open(false, "Player", catalog(&[200003]), scratch.profile());
        picker.activate(0);
        assert!(!picker.character_screen);
        assert!(picker.message.as_deref().unwrap().contains("players.lua"));
    }

    #[test]
    fn sandbox_opens_with_its_scripted_human_only() {
        let scratch = Scratch::new();
        let catalog = catalog(&[200003, 400002]);
        let mut picker = panel();
        picker.scripts_root = scratch.scripts(&catalog, HUMAN_ONLY);
        picker.open(true, "Player", catalog, scratch.profile());
        assert!(picker.character_screen && picker.message.is_none());
        let mut expected = vec![(0, Some(0))];
        expected.extend([(-1, None); 5]);
        assert_eq!(participants(&picker), expected);
    }
}

#[cfg(test)]
mod tutorial_progress_tests {
    use super::{tutorial_preselection, tutorial_tick_rect, tutorial_tick_rows};
    use openmt2001::level_catalog::{Catalog, Labels, Registration};

    fn catalog() -> Catalog {
        let mut catalog = Catalog::default();
        // Include a completed scenario ahead of the registered tutorial rows.
        for id in std::iter::once(200003).chain(crate::scenarios::TUTORIALS.iter().map(|t| t.id)) {
            catalog
                .register(
                    Registration {
                        id: id as i32,
                        directory: format!("level{id}").into_bytes(),
                        labels: Labels::Localized {
                            title: 0,
                            description: 0,
                        },
                        checksum: 0,
                    },
                    false,
                    true,
                )
                .unwrap();
        }
        catalog.set_level_info(200003, 1, [1; 3]);
        catalog
    }

    #[test]
    fn none_done_selects_first_without_ticks() {
        let catalog = catalog();
        assert_eq!(tutorial_preselection(&catalog), Some(0));
        assert!(tutorial_tick_rows(Some(&catalog)).next().is_none());
        assert!(tutorial_tick_rows(None).next().is_none());
    }

    #[test]
    fn some_done_selects_first_gap_and_ticks_only_easy_completions() {
        let mut catalog = catalog();
        for (id, flags) in [
            (100000, [1, 0, 0]),
            (100001, [0, 1, 0]),
            (100002, [0, 0, 1]),
            (100004, [1, 1, 1]),
            (100012, [1, 0, 0]),
        ] {
            catalog.set_level_info(id, 0, flags);
        }
        assert_eq!(tutorial_preselection(&catalog), Some(3));
        assert_eq!(
            tutorial_tick_rows(Some(&catalog)).collect::<Vec<_>>(),
            [0, 4, 12]
        );
        assert_eq!(tutorial_tick_rect(0), [430., 94., 446., 106.]);
        assert_eq!(tutorial_tick_rect(4), [430., 142., 446., 154.]);
        assert_eq!(tutorial_tick_rect(12), [430., 238., 446., 250.]);
    }

    #[test]
    fn all_done_leaves_no_visible_selection_and_all_ticks() {
        let mut catalog = catalog();
        for tutorial in crate::scenarios::TUTORIALS {
            catalog.set_level_info(tutorial.id, 0, [1, 0, 0]);
        }
        assert_eq!(tutorial_preselection(&catalog), None);
        assert_eq!(
            tutorial_tick_rows(Some(&catalog)).collect::<Vec<_>>(),
            (0..13).collect::<Vec<_>>()
        );
    }

    #[test]
    fn restart_and_profile_switch_read_saved_tutorial_progress() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("TUTORIAL_PROGRESS");
        let alice = crate::campaign_store::profile_path(&scratch.0, b"Alice");
        let bob = crate::campaign_store::profile_path(&scratch.0, b"Bob");
        let mut active = catalog();
        for id in [100000, 100001, 100004] {
            active.set_level_info(id, 0, [1, 0, 0]);
        }
        crate::campaign_store::save_progress(&active, &alice).unwrap();

        // Rebuild registrations as a new process would, then load the profile.
        let mut restarted = catalog();
        crate::campaign_store::load_progress(&mut restarted, &alice).unwrap();
        assert_eq!(tutorial_preselection(&restarted), Some(2));
        assert_eq!(
            tutorial_tick_rows(Some(&restarted)).collect::<Vec<_>>(),
            [0, 1, 4]
        );
        crate::campaign_store::load_progress(&mut restarted, &bob).unwrap();
        assert_eq!(tutorial_preselection(&restarted), Some(0));
        assert!(tutorial_tick_rows(Some(&restarted)).next().is_none());
        crate::campaign_store::load_progress(&mut restarted, &alice).unwrap();
        assert_eq!(tutorial_preselection(&restarted), Some(2));
        assert_eq!(
            tutorial_tick_rows(Some(&restarted)).collect::<Vec<_>>(),
            [0, 1, 4]
        );
    }
}

#[cfg(test)]
mod click_cue_tests {
    use super::native_generic_click;

    #[test]
    fn scenario_tutorial_and_character_generic_children_only() {
        for i in 0..2 {
            assert!(native_generic_click(true, false, false, i));
            assert!(native_generic_click(true, false, true, i));
        }
        // Scenario difficulty radios and Tutorial list rows are separate
        // widgets; Character arrows are original 4a6ec0 generic children.
        for i in 2..5 {
            assert!(!native_generic_click(true, false, false, i));
        }
        assert!(native_generic_click(true, false, true, 2));
        assert!(native_generic_click(true, false, true, 3));
        assert!(!native_generic_click(true, false, true, 4));
        assert!(!native_generic_click(false, false, true, 0));
        assert!(!native_generic_click(true, true, true, 0));
        assert!(!native_generic_click(true, true, true, 2));
        assert!(native_generic_click(true, true, true, 1));
    }
}

#[cfg(test)]
mod tutorial_title_tests {
    #[cfg(feature = "capture")]
    use super::SinglePlayer;
    use super::{TUTORIAL_TITLE_COLORS, ui};
    use openmt2001::archive::ArchiveIndex;

    #[test]
    #[ignore = "requires original v1.4 Tutorial title fixture and archive"]
    fn tutorial_title_matches_original_painter_and_mesh() {
        let fixture = std::fs::read(openmt2001::fixtures::path("NATIVE_TUTORIAL_TITLE")).unwrap();
        assert_eq!(&fixture[..8], b"MTTUTL01");
        let mut at = 40;
        let mut word = || {
            let value = u32::from_le_bytes(fixture[at..at + 4].try_into().unwrap());
            at += 4;
            value
        };
        let part = word() as usize;
        assert_eq!(part, 6);
        let bounds: [f32; 4] = std::array::from_fn(|_| f32::from_bits(word()));
        let colors: [u32; 4] = std::array::from_fn(|_| word());
        assert_eq!(colors, TUTORIAL_TITLE_COLORS);
        assert_eq!(f32::from_bits(word()), 0.5);
        assert_eq!(at, fixture.len());
        let directory = std::fs::read(openmt2001::fixtures::path("ARCHIVE_DIR")).unwrap();
        let archive = std::fs::read(openmt2001::fixtures::path("ARCHIVE_BIN")).unwrap();
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let (_, regions) = ui::panel_base(
            &index,
            &archive,
            "gamedata2\\brand_new_panels\\tutorial_panel_v2.tm",
            &[part],
        )
        .unwrap();
        assert_eq!(regions[part], bounds);
    }

    #[test]
    #[cfg(feature = "capture")]
    #[ignore = "requires original v1.4 assets and offscreen graphics"]
    fn capture_singleplayer_panels_over_city() {
        use openmt2001::{
            flyby::CameraSample,
            render::Renderer,
            render_scene::{self, OriginalAssets, Request, Source},
        };
        let read = |name| std::fs::read(openmt2001::fixtures::path(name)).unwrap();
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let executable = openmt2001::fixtures::path("EXE");
        let installer = openmt2001::fixtures::path("PARAMETERS")
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let language = executable
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("US/language/usa");
        let offsets = std::fs::read(language.join("tycoon.off")).unwrap();
        let glyphs = std::fs::read(language.join("tycoon.bin")).unwrap();
        let mut at = 0usize;
        let rows = offsets
            .as_chunks::<2>()
            .0
            .iter()
            .map(|length| {
                let end = at + u16::from_le_bytes(*length) as usize;
                let row = &glyphs[at..end];
                at = end;
                row
            })
            .collect::<Vec<_>>();
        let strings = crate::tooltip::localized_strings(&installer, &rows).unwrap();
        let refs = strings.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let exe = read("OPENMT2001_EXE");
        // Open the original registration catalog with a fresh V2 profile.
        // This exercises the same progression filter as the visible menu.
        let image = openmt2001::pe::PeImage::parse(&exe).unwrap();
        let map_path = openmt2001::fixtures::path("MAP");
        let scripts = map_path.parent().unwrap().parent().unwrap();
        let mut panel =
            SinglePlayer::new(&index, &archive, &installer, scripts, &refs, &exe).unwrap();
        let mut catalog = crate::campaign_store::load_catalog(&image, scripts).unwrap();
        let scratch = openmt2001::fixtures::ScratchDirectory::new("FRONTEND");
        let fresh = scratch.0.join("capture-fresh-profile-missing.lua");
        assert!(!fresh.exists());
        crate::campaign_store::load_progress(&mut catalog, &fresh).unwrap();
        assert_eq!(super::scenario_rows_for(&catalog).len(), 1);
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let build_file = read("OPENMT2001_BUILD_FILE");
        let suncols = read("OPENMT2001_SUNCOLS");
        let map = read("OPENMT2001_INTRO_MAP");
        let scene = render_scene::assemble(Request {
            build_file: &build_file,
            source: Source::Map(std::str::from_utf8(&map).unwrap()),
            original: Some(OriginalAssets {
                executable: &exe,
                directory: &directory,
                archive: &archive,
            }),
            suncols: Some(&suncols),
            phase: Some(12),
            camera: Some(CameraSample {
                eye: openmt2001::gameplay_values::camera::WORLD_RESET_EYE,
                target: openmt2001::gameplay_values::camera::WORLD_RESET_TARGET,
                up: [0., 1., 0.],
                vertical_fov: openmt2001::gameplay_values::camera::MENU_VERTICAL_FOV,
            }),
            width: crate::frame_target::LOGICAL_SIZE[0],
            height: crate::frame_target::LOGICAL_SIZE[1],
            animated: true,
        })
        .unwrap();
        let overlay = panel.draw_tutorial(&renderer, None, false).unwrap();
        crate::capture_test::capture_scene_overlays(
            &renderer,
            &scene,
            &[&overlay],
            "frontend/tutorial-caption-city.png",
        );
        panel.open(true, "Capture", catalog.clone(), fresh.clone());
        assert!(panel.character_screen && panel.sandbox);
        assert_eq!(panel.character, 0); // The first token on a fresh Sandbox profile.
        let biography = super::CharacterBiography::new(
            &panel.scenario_list_tab,
            &panel.strings[panel.characters[panel.character].description],
            panel.character_panel.bounds[68],
        )
        .unwrap();
        assert_eq!(biography.pitch, 11.);
        assert!(biography.lines.len() <= biography.capacity());
        let first_token = panel.draw(&renderer, None, false).unwrap();
        crate::capture_test::capture_scene_overlays_at_size(
            &renderer,
            &scene,
            &[&first_token],
            "frontend/sandbox-first-token-biography-city.png",
            [1024, 768],
        );
        panel.open(false, "Capture", catalog, fresh);
        let scenario = panel.draw(&renderer, None, false).unwrap();
        crate::capture_test::capture_scene_overlays(
            &renderer,
            &scene,
            &[&scenario],
            "frontend/scenario-scrollbars-city.png",
        );
        panel.activate(0); // the unlocked Starting Out row opens Character Selection
        assert!(panel.character_screen);
        panel.activate(3);
        panel.activate(3); // right arrow twice, to token 2 from a new profile
        assert_eq!(panel.characters[panel.character].name, 1746);
        assert!(!panel.sandbox);
        let biography = super::CharacterBiography::new(
            &panel.scenario_list_tab,
            &panel.strings[panel.characters[panel.character].description],
            panel.character_panel.bounds[68],
        )
        .unwrap();
        assert_eq!(biography.pitch, 11.);
        assert!(biography.lines.len() <= biography.capacity());
        let dog = panel.draw(&renderer, None, false).unwrap();
        crate::capture_test::capture_scene_overlays_at_size(
            &renderer,
            &scene,
            &[&dog],
            "frontend/character-dog-biography-city.png",
            [1024, 768],
        );
    }
}
#[cfg(test)]
mod scenario_scroll_tests {
    use super::{
        SCENARIO_INFO_SCROLL, SCENARIO_LIST_SCROLL, scenario_rows_for, scenario_scroll_hit, ui,
    };

    #[test]
    #[ignore = "requires original v1.4 Scenario completion-cup fixture"]
    fn scenario_completion_cups_match_original_painter() {
        let fixture = std::fs::read(openmt2001::fixtures::path("NATIVE_SCENARIO_CUPS")).unwrap();
        assert_eq!(&fixture[..8], b"MTSCCP01");
        assert_eq!(fixture.len(), 8 + 32 + 12 * 4);
        let values: Vec<u32> = fixture[40..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|word| u32::from_le_bytes(*word))
            .collect();
        assert_eq!(&values[..7], &[242, 20, 98, 12, 17, 14, 0x874]);
        assert_eq!(
            &values[7..11],
            &[293, 294, 295, super::SCENARIO_CUP_EMPTY as u32]
        );
        assert_eq!(values[11], 2);
        for row in [0, 1, 5] {
            for cup in 0..3 {
                let left = values[0] + cup * values[1];
                let top = values[2] + row * values[3];
                assert_eq!(
                    super::scenario_cup_rect(row as usize, cup as usize),
                    [
                        left as f32,
                        top as f32,
                        (left + values[4]) as f32,
                        (top + values[5]) as f32
                    ]
                );
            }
        }
    }

    #[test]
    fn native_scenario_registration_flags_keep_one_display_row() {
        use openmt2001::level_catalog::{Catalog, Level, RECORD_SIZE};
        let mut catalog = Catalog::default();
        for (id, unlocked, tutorial, custom) in [
            (200003u32, true, false, false),
            (200004, false, false, false),
            (100000, true, true, false),
            (500001, true, false, true),
        ] {
            let mut bytes = [0u8; RECORD_SIZE];
            bytes[1] = 1;
            bytes[0x44c..0x450].copy_from_slice(&id.to_le_bytes());
            bytes[0x86c] = u8::from(unlocked);
            bytes[0x85c] = u8::from(tutorial);
            bytes[2] = u8::from(custom);
            catalog.levels.push(Level { bytes });
        }
        // Original 49b1da/49b1e4/49b1eb rejects tutorial, locked and
        // custom records before appending a native list row.
        assert_eq!(scenario_rows_for(&catalog), vec![200003]);
    }

    #[test]
    fn description_arrows_and_track_admit_only_an_overflowing_list() {
        let base = 6;
        assert_eq!(scenario_scroll_hit(0, 1, [596., 210.]), None);
        assert_eq!(scenario_scroll_hit(4, 1, [596., 210.]), Some(base));
        assert_eq!(scenario_scroll_hit(4, 1, [596., 388.]), Some(base + 1));
        assert_eq!(scenario_scroll_hit(4, 1, [596., 300.]), Some(base + 2));
        assert_eq!(scenario_scroll_hit(4, 1, [580., 300.]), None);
        let track = ui::slider_track(SCENARIO_INFO_SCROLL, true);
        assert_eq!(ui::slider_selection(track, 220., 4, true), 0);
        assert_eq!(ui::slider_selection(track, 377., 4, true), 4);
    }

    #[test]
    #[ignore = "requires original v1.4 scenario scrollbar fixture"]
    fn scenario_scrollbars_match_original_constructor_geometry() {
        let fixture =
            std::fs::read(openmt2001::fixtures::path("NATIVE_SCENARIO_SCROLLBARS")).unwrap();
        assert_eq!(&fixture[..8], b"MTSCSL01");
        let mut at = 40usize;
        let mut word = || {
            let value = u32::from_le_bytes(fixture[at..at + 4].try_into().unwrap());
            at += 4;
            value
        };
        assert_eq!(word(), 0x037f);
        assert_eq!(word(), 2);
        for (part, total) in [(24, SCENARIO_INFO_SCROLL), (8, SCENARIO_LIST_SCROLL)] {
            assert_eq!(word(), part);
            let source: [f32; 4] = std::array::from_fn(|_| f32::from_bits(word()));
            assert_eq!(source[2].round() as i32 - 16, total[0] as i32);
            let args: [i32; 4] = std::array::from_fn(|_| word() as i32);
            assert_eq!(
                args,
                [
                    total[0] as i32,
                    total[1] as i32,
                    (total[3] - total[1]) as i32,
                    1
                ]
            );
            let outer: [f32; 4] = std::array::from_fn(|_| f32::from_bits(word()));
            let track: [f32; 5] = std::array::from_fn(|_| f32::from_bits(word()));
            assert_eq!(outer, ui::slider_track(total, true));
            assert_eq!(track[..4], outer);
            assert_eq!(track[4], 0.5);
            for (expected, arrow) in [105, 93].into_iter().zip(ui::slider_arrows(total, true)) {
                assert_eq!(word(), expected);
                let actual: [f32; 4] = std::array::from_fn(|_| f32::from_bits(word()));
                assert_eq!(actual, arrow);
            }
        }
        assert_eq!(at, fixture.len());
    }
}
#[cfg(test)]
mod character_biography_tests {
    use super::{CharacterBiography, Surface, ascii, character_biography_lines, ui};
    use openmt2001::archive::ArchiveIndex;

    fn font() -> Vec<u8> {
        let mut tab = vec![0; 4 + 96 * 44];
        tab[..4].copy_from_slice(&96u32.to_le_bytes());
        for glyph in 0..96 {
            let at = 4 + glyph * 44;
            tab[at + 32..at + 36].copy_from_slice(&5i32.to_le_bytes());
            tab[at + 36..at + 40].copy_from_slice(&10i32.to_le_bytes());
            tab[at + 40..at + 44].copy_from_slice(&3i32.to_le_bytes());
        }
        tab
    }

    #[test]
    fn biography_production_paint_keeps_wraps_and_fractional_screen_pitch() {
        let tab = font();
        let text = ascii("AA BB CC DD EE FF GG HH II");
        let layout = CharacterBiography::new(&tab, &text, [10.25, 290.75, 30.75, 400.]).unwrap();
        assert_eq!(
            layout.lines,
            ["AA", "BB", "CC", "DD", "EE", "FF", "GG", "HH", "II"].map(ascii)
        );
        assert_eq!(
            layout.lines,
            character_biography_lines(&tab, &text, 20.5).unwrap()
        );
        let mut pages = vec![Surface::solid(), Surface::solid()];
        layout.paint(&mut pages, &tab, 0).unwrap();
        // Two glyphs, six vertices per glyph. Inspect the real paint output,
        // including baseline truncation and the callback's half-pixel offset.
        let tops = pages[0]
            .vertices
            .as_chunks::<12>()
            .0
            .iter()
            .map(|row| row.iter().map(|v| v[1]).reduce(f32::min).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            tops,
            [
                292.5, 303.5, 314.5, 325.5, 336.5, 347.5, 358.5, 369.5, 380.5
            ]
        );
        let screen_tops = tops
            .iter()
            .map(|top| (top * 1.6).floor() as i32)
            .collect::<Vec<_>>();
        assert_eq!(screen_tops, [468, 485, 503, 520, 538, 556, 573, 591, 608]);
    }

    #[test]
    fn biography_scroll_capacity_and_paint_use_measured_height_plus_gap() {
        let mut tab = font();
        let at = 4 + usize::from(b'W' - 32) * 44 + 36;
        tab[at..at + 4].copy_from_slice(&12i32.to_le_bytes());
        let layout =
            CharacterBiography::new(&tab, &ascii("AA BB CC DD"), [0., 20., 20., 58.]).unwrap();
        assert_eq!(layout.capacity(), 2);
        let mut pages = vec![Surface::solid(), Surface::solid()];
        layout.paint(&mut pages, &tab, 2).unwrap();
        assert_eq!(pages[0].vertices.len(), 24);
        assert_eq!(pages[0].vertices[2][1], 22.5);
        assert_eq!(pages[0].vertices[14][1], 35.5);
    }

    #[test]
    #[ignore = "requires original v1.4 Character biography fixture and archive"]
    fn original_biography_uses_font2_style0_and_fits() {
        let fixture =
            std::fs::read(openmt2001::fixtures::path("NATIVE_CHARACTER_BIOGRAPHY")).unwrap();
        assert_eq!(&fixture[..8], b"MTCHBIO1");
        let mut at = 40;
        let mut word = || {
            let value = u32::from_le_bytes(fixture[at..at + 4].try_into().unwrap());
            at += 4;
            value
        };
        let bounds: [f32; 4] = std::array::from_fn(|_| f32::from_bits(word()));
        assert_eq!(word(), 0); // style0
        assert_eq!(word(), 2); // original font index2
        let line_height = word();
        assert_eq!(line_height, 10);
        let length = word() as usize;
        let biography = &fixture[at..at + length];
        assert_eq!(at + length, fixture.len());

        let installer = openmt2001::fixtures::path("PARAMETERS")
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let font = std::fs::read(installer.join("Standard/fonts/tahoma11noantip.tab")).unwrap();
        let lines = character_biography_lines(&font, biography, bounds[2] - bounds[0]).unwrap();
        assert_eq!(lines.len(), 11);
        // The first and last lines open and close the supplied biography.
        assert_eq!([lines[0].len(), lines[10].len()], [49, 26]);
        assert!(biography.starts_with(&lines[0]));
        assert!(biography.ends_with(&lines[10]));
        let layout = CharacterBiography::new(&font, biography, bounds).unwrap();
        assert_eq!(layout.pitch, 11.);
        assert!(layout.capacity() >= lines.len());

        let directory = std::fs::read(openmt2001::fixtures::path("ARCHIVE_DIR")).unwrap();
        let archive = std::fs::read(openmt2001::fixtures::path("ARCHIVE_BIN")).unwrap();
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let (_, regions) = ui::panel_base(
            &index,
            &archive,
            "gamedata2\\brand_new_panels\\sp_token_V2.tm",
            &[68],
        )
        .unwrap();
        assert_eq!(regions[68], bounds);
    }
}
struct Panel {
    base: Vec<Surface>,
    bounds: Vec<[f32; 4]>,
}
struct Character {
    name: usize,
    description: usize,
    color: u32,
    token: usize,
    portrait: usize,
}
pub struct SinglePlayer {
    custom: Option<custom::Custom>,
    scenario: Panel,
    tutorial_panel: Panel,
    character_panel: Panel,
    highlight: ui::LobbyHighlight,
    generic: Vec<Surface>,
    characters: Vec<Character>,
    fonts: Vec<Surface>,
    tab: Vec<u8>,
    scenario_list_fonts: Vec<Surface>,
    scenario_list_tab: Vec<u8>,
    slot_fonts: Vec<Surface>,
    slot_tab: Vec<u8>,
    title_fonts: Vec<Surface>,
    title_tab: Vec<u8>,
    strings: Vec<Vec<u8>>,
    pub visible: bool,
    character_screen: bool,
    tutorial_screen: bool,
    sandbox: bool,
    difficulty: usize,
    scenario_id: Option<u32>,
    scenario_rows: Vec<u32>,
    scenario_first: usize,
    tutorial_index: Option<usize>,
    character: usize,
    inspected_slot: usize,
    // Concrete text-control first-line survives clear/repopulate and Back.
    biography_first: std::cell::Cell<usize>,
    // Runtime/profile bytes; convert to glyph indices only at the draw boundary.
    name: Vec<u8>,
    catalog: Option<openmt2001::level_catalog::Catalog>,
    /// Scripts directory holding each level's `players.lua`.
    scripts_root: PathBuf,
    /// Campaign and Sandbox participants shown on Character Selection. Custom
    /// scenarios keep theirs in `custom.roster`.
    roster: Option<openmt2001::player_script::PendingRoster>,
    profile_path: Option<PathBuf>,
    /// Notices about the player's files, for the window to show.
    pub notices: Vec<String>,
    pub request: Option<Setup>,
    pub busy: bool,
    pub message: Option<String>,
    description_first: usize,
    pointer_position: Option<[f32; 2]>,
    pub ui_tick: u32,
}
fn native_generic_click(visible: bool, busy: bool, character_screen: bool, i: usize) -> bool {
    visible && (!busy || i == 1) && if character_screen { i < 4 } else { i < 2 }
}
fn scenario_scroll_hit(maximum: usize, rows: usize, point: [f32; 2]) -> Option<usize> {
    picker_scroll_hit(SCENARIO_INFO_SCROLL, maximum, 5 + rows, point)
}
fn picker_scroll_hit(
    bounds: [f32; 4],
    maximum: usize,
    base: usize,
    point: [f32; 2],
) -> Option<usize> {
    if maximum == 0 {
        return None;
    }
    let inside =
        |[l, t, r, b]: [f32; 4]| point[0] >= l && point[0] <= r && point[1] >= t && point[1] <= b;
    if let Some(side) = ui::slider_arrows(bounds, true).into_iter().position(inside) {
        return Some(base + side);
    }
    inside(ui::slider_track(bounds, true)).then_some(base + 2)
}
fn scenario_levels(
    catalog: &openmt2001::level_catalog::Catalog,
) -> impl Iterator<Item = &openmt2001::level_catalog::Level> {
    // 48d9f0(mode0) supplies single-player records; 49b1b0 then checks
    // tutorial, unlock and kind flags and associates each row with its real ID.
    catalog.levels.iter().filter(|level| {
        level.single_player() && !level.tutorial() && level.unlocked() && level.bytes[2] == 0
    })
}
fn scenario_rows_for(catalog: &openmt2001::level_catalog::Catalog) -> Vec<u32> {
    scenario_levels(catalog).map(|level| level.id()).collect()
}
fn scenario_preselection(catalog: &openmt2001::level_catalog::Catalog) -> Option<u32> {
    // 49b250 leaves the selection empty if every eligible row has any cup.
    scenario_levels(catalog)
        .find(|level| level.completed() == [false; 3])
        .map(|level| level.id())
}
fn scenario_cup_rect(row: usize, cup: usize) -> [f32; 4] {
    let left = 242. + 20. * cup as f32;
    let top = 98. + SCENARIO_ROW_HEIGHT * row as f32;
    [left, top, left + 17., top + 14.]
}

fn tutorial_level(
    catalog: Option<&openmt2001::level_catalog::Catalog>,
    id: u32,
) -> Option<&openmt2001::level_catalog::Level> {
    catalog?
        .levels
        .iter()
        .find(|level| level.single_player() && level.id() == id)
}

fn tutorial_completed(catalog: Option<&openmt2001::level_catalog::Catalog>, id: u32) -> [bool; 3] {
    tutorial_level(catalog, id)
        .map(|level| level.completed())
        .unwrap_or([false; 3])
}

struct TutorialRow<'a> {
    id: u32,
    record: Option<&'a openmt2001::level_catalog::Level>,
}

fn tutorial_rows(
    catalog: Option<&openmt2001::level_catalog::Catalog>,
) -> impl Iterator<Item = TutorialRow<'_>> {
    // 49c800 preserves registration order, taking only single-player records
    // with the tutorial flag. Unlock and custom flags do not filter this list.
    let registered = catalog.into_iter().flat_map(|catalog| {
        catalog
            .levels
            .iter()
            .filter(|level| level.single_player() && level.tutorial())
            .map(|level| TutorialRow {
                id: level.id(),
                record: Some(level),
            })
    });
    // Fixed-list fallback only when no records are available. A populated
    // catalog with no tutorial registrations intentionally produces no rows.
    let fallback = crate::scenarios::TUTORIALS
        .iter()
        .filter(move |_| catalog.is_none_or(|catalog| catalog.levels.is_empty()))
        .map(|tutorial| TutorialRow {
            id: tutorial.id,
            record: None,
        });
    registered.chain(fallback)
}

fn tutorial_preselection(catalog: &openmt2001::level_catalog::Catalog) -> Option<usize> {
    // 49c890 skips tutorials completed at any difficulty. When all are done,
    // the original requests the row past the list, leaving no visible selection.
    tutorial_rows(Some(catalog)).position(|row| {
        row.record
            .is_none_or(|level| level.completed() == [false; 3])
    })
}

fn tutorial_tick_rows(
    catalog: Option<&openmt2001::level_catalog::Catalog>,
) -> impl Iterator<Item = usize> {
    // 49cb0a reads only the Easy flag, unlike the open-time selection rule.
    tutorial_rows(catalog)
        .enumerate()
        .filter_map(move |(row, tutorial)| {
            tutorial_completed(catalog, tutorial.id)[0].then_some(row)
        })
}

fn tutorial_tick_rect(row: usize) -> [f32; 4] {
    let top = 94. + TUTORIAL_ROW_HEIGHT * row as f32;
    [430., top, 446., top + 12.]
}

// Ordinary campaign description: 499707..499848 builds a Font2 rich-text
// child from Info8 minus the always-reserved scrollbar. 440650 sets inset3;
// 441279..44129d subtracts both insets before 4e7a90 wraps with glyph gap -1.
// Custom shares this Info8 child; Skirmish uses the same layout for Info7.
// Tutorial uses the same payload without reserving a scrollbar strip.
pub(crate) struct CampaignDescription {
    offsets: Vec<usize>,
    text: Vec<u8>,
    child: [f32; 4],
    origin: [f32; 2],
    visible: usize,
}
impl CampaignDescription {
    // Rich-text children use Font2's 10-unit W height plus the native gap2.
    // Keep this independent of LIST BOX row spacing.
    const LINE_PITCH: f32 = 12.;

    pub(crate) fn new(tab: &[u8], text: &[u8], bounds: [f32; 4]) -> Result<Self, String> {
        let mut child = bounds;
        child[2] -= SCENARIO_INFO_SCROLL[2] - SCENARIO_INFO_SCROLL[0];
        Self::child(tab, text, child)
    }

    // 49c5a9..49c66c constructs Tutorial details over the full mesh region,
    // selects Font2 and configures style0 with both insets3. No scrollbar.
    fn child(tab: &[u8], text: &[u8], child: [f32; 4]) -> Result<Self, String> {
        let [left, top, _, bottom] = child;
        // Keep the fractional mesh edges until native toward-zero conversion.
        let width = (f64::from(child[2]) - f64::from(left) - 6.).trunc();
        if child.iter().any(|v| !v.is_finite())
            || bottom <= top
            || width < 1.
            || width > f64::from(i32::MAX)
        {
            return Err("invalid campaign description bounds".into());
        }
        let (offsets, text) = openmt2001::prompt_queue::wrap_with_gap(tab, text, width as i32, -1)?;
        Ok(Self {
            offsets,
            text,
            child,
            // 4406a0 style0: integer left + inset3 + 2, integer(top+3).
            origin: [left.trunc() + 5., (top + 3.).trunc()],
            // Preserve the existing whole-row capacity, independent of inset.
            // W height10 + native vertical gap2 remains a 12-unit pitch.
            visible: ((bottom - top) / Self::LINE_PITCH) as usize,
        })
    }
    pub(crate) fn rows(&self) -> impl Iterator<Item = &[u8]> {
        self.offsets.windows(2).map(|range| {
            let end = range[1].saturating_sub(1).min(self.text.len());
            &self.text[range[0].min(end)..end]
        })
    }
    pub(crate) fn capacity(&self) -> usize {
        self.visible
    }
    pub(crate) fn limit(&self) -> usize {
        self.offsets
            .len()
            .saturating_sub(1)
            .saturating_sub(self.visible)
    }
    fn wheel(&self, first: usize, delta: i32) -> usize {
        (first as i64 + i64::from(delta)).clamp(0, self.limit() as i64) as usize
    }
    pub(crate) fn paint(
        &self,
        pages: &mut [Surface],
        tab: &[u8],
        first: usize,
    ) -> Result<(), String> {
        // Use exactly the same visible-row capacity as limit/wheel/track.
        // ui::text retains its existing glyph renderer and child-edge clipping.
        for (line, text) in self.rows().skip(first).take(self.visible).enumerate() {
            ui::text(
                pages,
                tab,
                text,
                [
                    self.origin[0],
                    self.origin[1] + line as f32 * Self::LINE_PITCH,
                    self.child[2],
                    self.child[3],
                ],
                false,
                0xffffffff,
            )?;
        }
        Ok(())
    }
}

fn character_biography_lines(
    tab: &[u8],
    encoded: &[u8],
    width: f32,
) -> Result<Vec<Vec<u8>>, String> {
    let (offsets, wrapped) =
        openmt2001::prompt_queue::wrap_with_gap(tab, encoded, width.trunc() as i32, -1)?;
    Ok(offsets
        .windows(2)
        .map(|range| {
            let end = range[1].saturating_sub(1).min(wrapped.len());
            wrapped[range[0].min(end)..end].to_vec()
        })
        .collect())
}

struct CharacterBiography {
    lines: Vec<Vec<u8>>,
    bounds: [f32; 4],
    pitch: f32,
}
impl CharacterBiography {
    fn new(tab: &[u8], encoded: &[u8], bounds: [f32; 4]) -> Result<Self, String> {
        let lines = character_biography_lines(tab, encoded, bounds[2] - bounds[0])?;
        let at = 4 + usize::from(b'W' - 32) * 44 + 36;
        let height = i32::from_le_bytes(
            tab.get(at..at + 4)
                .ok_or("font W height metric")?
                .try_into()
                .unwrap(),
        );
        // 4a7e7e sets this widget's vertical gap to 1. 4406a0 adds it
        // to the measured W height (10 for Font2), independently of wrapping.
        let pitch = height as f32 + 1.;
        if bounds.iter().any(|v| !v.is_finite()) || bounds[3] <= bounds[1] {
            return Err("invalid character biography bounds".into());
        }
        Ok(Self {
            lines,
            bounds,
            pitch,
        })
    }

    fn capacity(&self) -> usize {
        // 441940 measures whole rows using the same pitch as the painter.
        (((self.bounds[3] - self.bounds[1]) / self.pitch) as usize).max(1)
    }

    fn paint(&self, pages: &mut [Surface], tab: &[u8], first: usize) -> Result<(), String> {
        for (line, text) in self
            .lines
            .iter()
            .skip(first)
            .take(self.capacity())
            .enumerate()
        {
            let mut bounds = self.bounds;
            // 440ba0 places each row from the integer baseline and row index.
            // Retain float coordinates through viewport scaling: 11 units
            // become 17.6 pixels at 1024x768, without rounding every advance.
            bounds[1] = self.bounds[1].trunc() + line as f32 * self.pitch;
            ui::text_widget_style0(pages, tab, text, bounds, 0xffffffff)?;
        }
        Ok(())
    }
}
impl SinglePlayer {
    pub fn hover_pulses(&self, hovered: Option<usize>) -> bool {
        if !self.visible || self.character_screen {
            return false;
        }
        let Some(hovered) = hovered else {
            return false;
        };
        if self.tutorial_screen {
            return hovered.checked_sub(2).is_some_and(|row| {
                row < tutorial_rows(self.catalog.as_ref()).count()
                    && self.tutorial_index != Some(row)
            });
        }
        if let Some(custom) = &self.custom {
            return hovered
                .checked_sub(11)
                .and_then(|row| custom.rows.get(row))
                .is_some_and(
                    |row| matches!(row, custom::Row::Level(i) if custom.selected != Some(*i)),
                );
        }
        hovered
            .checked_sub(5)
            .and_then(|row| self.scenario_rows.get(row))
            .is_some_and(|id| self.scenario_id != Some(*id))
    }

    pub(crate) fn apply_board_language(&mut self, strings: &[Vec<u8>]) -> Result<(), String> {
        let rows = strings.iter().map(Vec::as_slice).collect::<Vec<_>>();
        self.strings = rows
            .iter()
            .map(|row| crate::scenarios::currency_text(row, &rows))
            .collect::<Result<_, _>>()?;
        Ok(())
    }

    #[allow(dead_code)]
    pub fn new(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        scripts: &Path,
        strings: &[&[u8]],
        executable: &[u8],
    ) -> Result<Self, String> {
        let pe = PeImage::parse(executable)?;
        Self::new_with_image(index, archive, installer, scripts, strings, &pe)
    }

    pub fn new_with_image(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        scripts: &Path,
        strings: &[&[u8]],
        pe: &PeImage<'_>,
    ) -> Result<Self, String> {
        let panel = |name: &str, parts: &[usize]| -> Result<Panel, String> {
            let (base, bounds) = ui::panel_base(index, archive, name, parts)?;
            Ok(Panel { base, bounds })
        };
        let payload = |name: &str| -> Result<&[u8], String> {
            let e = index
                .find(name)
                .ok_or_else(|| format!("missing setup asset {name}"))?;
            archive
                .get(e.offset as usize..(e.offset + e.length) as usize)
                .ok_or("setup asset range".into())
        };
        let texture = TextureSet::parse(payload("gamedata2\\font640\\textures.gtd")?)
            .map_err(|e| e.to_string())?;
        let generic = TextureSet::parse(payload("gamedata2\\GenericTextures640\\textures.gtd")?)
            .map_err(|e| e.to_string())?
            .textures
            .iter()
            .map(Surface::from_cached_texture)
            .collect();
        // 4a8c68 indexes these40-byte descriptors; 4a8cb2/4a8cd9 draw token/portrait.
        let characters = pe
            .game_data()?
            .get(openmt2001::game_data::front_end::CHARACTER_RECORDS)
            .map_err(|error| error.to_string())?
            .rows
            .iter()
            .map(|row| Character {
                name: row.name.0 as usize,
                description: row.description.0 as usize,
                color: row.color,
                token: row.token as usize,
                portrait: row.portrait as usize,
            })
            .collect();
        Ok(Self {
            custom: None,
            scenario: panel(
                "gamedata2\\brand_new_panels\\SP_Scenario_V2.tm",
                &[0, 1, 2, 3, 4, 5, 7],
            )?,
            tutorial_panel: panel(
                "gamedata2\\brand_new_panels\\tutorial_panel_v2.tm",
                &(0..14).collect::<Vec<_>>(),
            )?,
            character_panel: panel(
                "gamedata2\\brand_new_panels\\sp_token_V2.tm",
                &[0, 1, 2, 3, 4, 5, 6, 7, 9, 10, 11, 12, 13, 14],
            )?,
            highlight: ui::LobbyHighlight::default(),
            generic,
            characters,
            fonts: texture.textures[2..4]
                .iter()
                .map(Surface::from_cached_texture)
                .collect(),
            tab: fs::read(installer.content_join("Standard/fonts/tahoma12bldnoantip.tab"))
                .map_err(|e| e.to_string())?,
            // 4997d3/4997e5, 499904/499916 and 49c65a/49c72d select Font2
            // for the Scenario and Tutorial descriptions and list columns.
            scenario_list_fonts: texture.textures[4..6]
                .iter()
                .map(Surface::from_cached_texture)
                .collect(),
            scenario_list_tab: fs::read(
                installer.content_join("Standard/fonts/tahoma11noantip.tab"),
            )
            .map_err(|e| e.to_string())?,
            // 4a82ed..4a8388 select font3 for all six name/Locked widgets.
            slot_fonts: texture.textures[6..8]
                .iter()
                .map(Surface::from_cached_texture)
                .collect(),
            slot_tab: fs::read(installer.content_join("Standard/fonts/tahoma10bldnoantip.tab"))
                .map_err(|e| e.to_string())?,
            title_fonts: texture.textures[8..10]
                .iter()
                .map(Surface::from_cached_texture)
                .collect(),
            title_tab: fs::read(installer.content_join("Standard/fonts/coppgoth23p.tab"))
                .map_err(|e| e.to_string())?,
            strings: strings
                .iter()
                .map(|s| crate::scenarios::currency_text(s, strings))
                .collect::<Result<_, _>>()?,
            visible: false,
            character_screen: false,
            tutorial_screen: false,
            sandbox: false,
            difficulty: 0,
            scenario_id: None,
            scenario_rows: vec![],
            scenario_first: 0,
            tutorial_index: None,
            character: 0,
            inspected_slot: 0,
            biography_first: std::cell::Cell::new(0),
            name: vec![],
            catalog: None,
            scripts_root: scripts.to_path_buf(),
            roster: None,
            profile_path: None,
            notices: Vec::new(),
            request: None,
            busy: false,
            message: None,
            description_first: 0,
            pointer_position: None,
            ui_tick: 0,
        })
    }
    pub fn open(
        &mut self,
        sandbox: bool,
        name: &str,
        mut catalog: openmt2001::level_catalog::Catalog,
        profile_path: PathBuf,
    ) {
        self.custom = None;
        self.visible = true;
        self.tutorial_screen = false;
        self.sandbox = sandbox;
        self.character_screen = sandbox;
        self.inspected_slot = 0;
        self.difficulty = 0;
        // Fail closed before loading another profile's selection/catalog.
        self.request = None;
        self.busy = true;
        self.catalog = None;
        self.roster = None;
        self.scenario_id = None;
        self.scenario_rows.clear();
        self.scenario_first = 0;
        self.name = crate::ui::text_field::code_page(name);
        self.profile_path = Some(profile_path.clone());
        let root = profile_path.parent().and_then(|p| p.parent());
        let Some(root) = root else {
            self.fail("Profile root missing".into());
            self.custom = None;
            self.visible = true;
            return;
        };
        let (token, notice) = crate::menu::preferred_token::load_or_keep(
            &crate::menu::preferred_token::path(root, &crate::ui::text_field::code_page(name)),
        );
        self.notices.extend(notice);
        self.character = token;
        self.name = crate::ui::text_field::code_page(name);
        // Original 49b1b0 walks registration order and appends only
        // non-tutorial, unlocked, non-custom scenario records.
        self.scenario_rows = scenario_rows_for(&catalog);
        self.scenario_id = scenario_preselection(&catalog);
        catalog.difficulty = 0;
        self.catalog = Some(catalog);
        self.profile_path = Some(profile_path);
        self.request = None;
        self.busy = false;
        self.message = None;
        self.description_first = 0;
        self.pointer_position = None;
        // Sandbox opens straight onto Character Selection.
        if sandbox && let Err(error) = self.load_roster() {
            self.fail(error);
        }
    }
    /// Original 0x4a8420 runs as Character Selection opens: it clears all six
    /// participant records, evaluates the selected level's required
    /// `players.lua` at the current difficulty, puts the human in slot 0 with
    /// the preferred token and resolves duplicate tokens (0x4a8610).
    fn load_roster(&mut self) -> Result<(), String> {
        self.roster = None;
        let id = if self.sandbox {
            400002
        } else {
            self.scenario_id.ok_or("Choose a scenario")?
        };
        let catalog = self
            .catalog
            .as_ref()
            .ok_or("Selected profile catalog is unavailable")?;
        let level = &catalog.levels[catalog
            .find(id)
            .ok_or("Selected scenario is not registered")?];
        let directory = std::str::from_utf8(level.directory())
            .map_err(|_| "Scenario directory is not UTF-8")?;
        let relative = format!("{directory}/players.lua");
        let path = openmt2001::campaign_store::original_path(&self.scripts_root, &relative)?
            .ok_or_else(|| format!("{relative} is missing"))?;
        let source = fs::read(&path).map_err(|e| format!("{relative}: {e}"))?;
        let mut roster = openmt2001::player_script::PendingRoster::default();
        roster.load_normal(
            directory,
            &source,
            self.difficulty as i32,
            i32::try_from(self.character).map_err(|_| "character index overflow")?,
        )?;
        self.roster = Some(roster);
        Ok(())
    }
    /// The participant records Character Selection displays.
    fn roster(&self) -> Option<&openmt2001::player_script::PendingRoster> {
        match &self.custom {
            Some(custom) => custom.roster.as_ref(),
            None => self.roster.as_ref(),
        }
    }
    pub fn open_tutorial(
        &mut self,
        name: &str,
        catalog: openmt2001::level_catalog::Catalog,
        profile_path: PathBuf,
    ) {
        self.custom = None;
        self.visible = true;
        self.tutorial_screen = true;
        self.character_screen = false;
        self.sandbox = false;
        self.difficulty = 0;
        self.character = 0;
        self.name = crate::ui::text_field::code_page(name);
        self.tutorial_index = tutorial_preselection(&catalog);
        self.catalog = Some(catalog);
        self.profile_path = Some(profile_path);
        self.request = None;
        self.busy = false;
        self.message = None;
        self.description_first = 0;
        self.pointer_position = None;
    }
    pub fn reload_progress(&mut self) -> Result<(), String> {
        let Some(path) = &self.profile_path else {
            return Ok(());
        };
        let base = self.catalog.as_ref().ok_or("Campaign catalog missing")?;
        let (fresh, notice) = crate::campaign_store::load_progress_or_keep(base, path);
        self.notices.extend(notice);
        let catalog = self.catalog.insert(fresh);
        if self.tutorial_screen {
            self.tutorial_index = tutorial_preselection(catalog);
            self.description_first = 0;
        } else if self.custom.is_none() {
            self.scenario_rows = scenario_rows_for(catalog);
            if !self
                .scenario_id
                .is_some_and(|id| self.scenario_rows.contains(&id))
            {
                self.scenario_id = scenario_preselection(catalog);
            }
        }
        if self.custom.is_none() && !self.tutorial_screen {
            self.scenario_first = self.scenario_first.min(self.scenario_list_limit());
        }
        self.message = None;
        Ok(())
    }
    pub fn count(&self) -> usize {
        if self.custom.is_some() && !self.character_screen {
            return self.custom_count();
        }
        if self.tutorial_screen {
            2 + tutorial_rows(self.catalog.as_ref()).count()
        } else if self.character_screen {
            4
        } else {
            5 + self.scenario_rows.len()
                + if self.scenario_list_limit() > 0 {
                    6
                } else if self.scenario_description_limit() > 0 {
                    3
                } else {
                    0
                }
        }
    }
    // 431c90 selects rows on every event5; 42f2b0 radios latch held entry.
    // 431f50 creates mode4 scrollbar arrows, serviced by 443360.
    pub(crate) fn held_control(&self, i: usize) -> Option<crate::menu::PickerControl> {
        use crate::menu::PickerControl::{Radio, Row, ScrollArrow};
        if !self.visible || self.busy || self.character_screen || !self.keyboard_enabled(i) {
            return None;
        }
        if self.tutorial_screen {
            return (i >= 2 && i < self.count()).then_some(Row);
        }
        if (2..=4).contains(&i) {
            return Some(Radio);
        }
        if let Some(custom) = &self.custom {
            return match i {
                5 | 6 if self.scenario_description_limit() > 0 => Some(ScrollArrow(0)),
                8 | 9 if self.custom_list_limit() > 0 => Some(ScrollArrow(1)),
                11.. if matches!(custom.rows.get(i - 11), Some(custom::Row::Level(_))) => Some(Row),
                _ => None,
            };
        }
        if (5..5 + self.scenario_rows.len()).contains(&i) {
            Some(Row)
        } else if self.scenario_description_limit() > 0
            && (5 + self.scenario_rows.len()..7 + self.scenario_rows.len()).contains(&i)
        {
            Some(ScrollArrow(0))
        } else if self.scenario_list_limit() > 0
            && (8 + self.scenario_rows.len()..10 + self.scenario_rows.len()).contains(&i)
        {
            Some(ScrollArrow(1))
        } else {
            None
        }
    }
    /// The Scenario and Tutorial bottom children and the Character bottom
    /// children/arrows are original 43ed20 widgets with 443360 press audio.
    /// Scenario difficulty radios and both list families use other widgets.
    pub fn generic_click_enabled(&self, i: usize) -> bool {
        if !self.keyboard_enabled(i) {
            return false;
        }
        native_generic_click(self.visible, self.busy, self.character_screen, i)
    }
    /// Radios use image triggers (0x4992f0 -> 0x43ef70 -> 0x42f1e0),
    /// which share the hand with the ordinary buttons. List rows and slider
    /// children also inherit the base widget cursor (0x43e700/43e870).
    pub fn enabled_cursor_hover(&self, point: [f32; 2]) -> bool {
        if !self.visible {
            return false;
        }
        self.hit(point)
            .is_some_and(|i| self.keyboard_enabled(i) && (!self.busy || i == 1))
    }
    /// Identity of the actual active displayed roster slot, never an editable
    /// human selection. Ordinary non-Custom display has only its human slot.
    fn participant_character(&self, slot: usize) -> Option<usize> {
        if slot >= 6 {
            return None;
        }
        if let Some(roster) = self.roster() {
            let record = roster.records[slot];
            return (record.kind != -1 && (0..10).contains(&record.character))
                .then_some(record.character as usize);
        }
        (slot == 0).then_some(self.character)
    }
    fn biography_character(&self) -> usize {
        self.participant_character(self.inspected_slot)
            .unwrap_or(self.character)
    }
    /// Root fallback only: real generic children own their rectangles first.
    /// Called once on physical Left's fresh DOWN by Menu, never by pointer motion.
    pub fn inspect_participant_press(&mut self, point: [f32; 2], right: bool) -> bool {
        if !self.visible
            || !self.character_screen
            || self.busy
            || self.message.is_some()
            || right
            || self.hit(point).is_some()
        {
            return false;
        }
        let mut admitted = false;
        for slot in 0..6 {
            let [l, t, r, b] = self.character_panel.bounds[35 + slot];
            if point[0] > l
                && point[0] < r
                && point[1] >= t
                && point[1] <= b
                && self.participant_character(slot).is_some()
            {
                self.inspected_slot = slot;
                // Same-slot press still invalidates/rebuilds the menu scene.
                // Original clear+identify does not reset first-line.
                admitted = true;
            }
        }
        admitted
    }
    fn biography_first_for_rows(&self, rows: usize) -> usize {
        let first = self.biography_first.get();
        if first > rows {
            self.biography_first.set(0);
            0
        } else {
            first
        }
    }
    pub fn pointer(&mut self, p: [f32; 2]) {
        self.pointer_position = Some(p);
    }
    pub fn is_scroll_track(&self, origin: Option<usize>) -> bool {
        if self.custom.is_some() {
            return !self.character_screen && matches!(origin, Some(7 | 10));
        }
        self.visible
            && !self.tutorial_screen
            && !self.character_screen
            && ((self.scenario_description_limit() > 0
                && origin == Some(7 + self.scenario_rows.len()))
                || (self.scenario_list_limit() > 0
                    && origin == Some(10 + self.scenario_rows.len())))
    }
    pub fn drag_track(&mut self, origin: Option<usize>, p: [f32; 2]) -> bool {
        if self.custom.is_some() && self.is_scroll_track(origin) {
            self.pointer_position = Some(p);
            self.custom_scroll_control(7, origin == Some(10));
            return true;
        }
        if !self.is_scroll_track(origin) {
            return false;
        }
        self.pointer_position = Some(p);
        let list = origin == Some(10 + self.scenario_rows.len());
        let (bounds, maximum) = if list {
            (SCENARIO_LIST_SCROLL, self.scenario_list_limit())
        } else {
            (SCENARIO_INFO_SCROLL, self.scenario_description_limit())
        };
        let next = ui::slider_selection(ui::slider_track(bounds, true), p[1], maximum as i32, true)
            as usize;
        let first = if list {
            &mut self.scenario_first
        } else {
            &mut self.description_first
        };
        let changed = next != *first;
        *first = next;
        changed
    }
    fn scenario_list_limit(&self) -> usize {
        self.scenario_list_layout()
            .map(|layout| {
                ui::list_slider_extent(self.scenario_rows.len(), layout.visible_rows()) as usize
            })
            .unwrap_or(0)
    }
    fn scroll_campaign_list(&mut self, delta: i32) {
        self.scenario_first = (self.scenario_first as i32 + delta)
            .clamp(0, self.scenario_list_limit() as i32) as usize;
    }
    fn scroll_campaign_description(&mut self, delta: i32) {
        if let Ok(layout) = self.campaign_description() {
            self.description_first = layout.wheel(self.description_first, delta);
        }
    }
    fn campaign_description(&self) -> Result<CampaignDescription, String> {
        CampaignDescription::new(
            &self.scenario_list_tab,
            &self.scenario_record_text(false),
            self.scenario.bounds[24],
        )
    }
    fn scenario_description_limit(&self) -> usize {
        self.campaign_description()
            .map(|layout| layout.limit())
            .unwrap_or(0)
    }
    fn scenario_record_text(&self, title: bool) -> Vec<u8> {
        if self.custom.is_some() {
            return self.custom_text(title);
        }
        let Some(id) = self.scenario_id else {
            return if title {
                self.strings.get(0x66e).cloned().unwrap_or_default()
            } else {
                vec![]
            };
        };
        self.scenario_record_text_at(id, title)
    }
    fn scenario_record_text_at(&self, id: u32, title: bool) -> Vec<u8> {
        let fallback = level_labels(id)
            .and_then(|labels| self.strings.get(if title { labels.0 } else { labels.1 }))
            .cloned()
            .unwrap_or_default();
        let Some(level) = self
            .catalog
            .as_ref()
            .and_then(|c| c.find(id).map(|i| &c.levels[i]))
        else {
            return fallback;
        };
        self.record_text(level, title, fallback)
    }
    fn record_text(
        &self,
        level: &openmt2001::level_catalog::Level,
        title: bool,
        fallback: Vec<u8>,
    ) -> Vec<u8> {
        match level.labels() {
            openmt2001::level_catalog::Labels::Localized {
                title: name,
                description,
            } => self
                .strings
                .get((if title { name } else { description }) as usize)
                .cloned()
                .unwrap_or(fallback),
            openmt2001::level_catalog::Labels::Literal {
                title: name,
                description,
            } => (if title { name } else { description })
                .into_iter()
                .map(|byte| {
                    if (32..=126).contains(&byte) {
                        byte - 32
                    } else {
                        b'?' - 32
                    }
                })
                .collect(),
        }
    }
    fn tutorial_record_text(&self, title: bool) -> Vec<u8> {
        self.tutorial_index
            .and_then(|row| tutorial_rows(self.catalog.as_ref()).nth(row))
            .map(|row| {
                tutorial_level(self.catalog.as_ref(), row.id)
                    .map(|level| self.record_text(level, title, vec![]))
                    .unwrap_or_else(|| self.scenario_record_text_at(row.id, title))
            })
            .unwrap_or_else(|| {
                if title {
                    self.strings.get(0x66e).cloned().unwrap_or_default()
                } else {
                    vec![]
                }
            })
    }
    /// Record an engine-side failure. The original panel has no status line
    /// for these, so it is logged rather than drawn.
    pub fn fail(&mut self, error: String) {
        eprintln!("Single Player: {error}");
        self.message = Some(error);
    }
    pub fn back(&mut self) {
        self.busy = false;
        self.request = None;
        self.message = None;
        if self.tutorial_screen {
            self.tutorial_screen = false;
            self.visible = false;
        } else if self.character_screen && !self.sandbox {
            // 4a8e50 presents the parent picker through its open handler
            // (49b250/499f90), rebuilding selection and restoring Easy.
            self.character_screen = false;
            self.roster = None;
            self.difficulty = 0;
            self.scenario_first = 0;
            if let Some(catalog) = self.catalog.as_mut() {
                catalog.difficulty = 0;
                self.scenario_rows = scenario_rows_for(catalog);
                self.scenario_id = scenario_preselection(catalog);
            }
            self.reset_custom_picker();
        } else {
            self.visible = false;
        }
        self.description_first = 0;
    }
    fn choose_character(&mut self, value: usize) -> Result<(), String> {
        let root = self
            .profile_path
            .as_ref()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .ok_or("Profile root missing")?;
        crate::menu::preferred_token::Token::new(value)?
            .save(&crate::menu::preferred_token::path(root, &self.name))?;
        self.character = value;
        self.inspected_slot = 0;
        if self.custom.is_some() {
            self.custom_roster()?;
        } else if let Some(roster) = self.roster.as_mut() {
            // Original 0x4a8e50 arrows set only slot 0's token, then 0x4a8610
            // restores each opponent's scripted token, substituting the next
            // free one when the human now holds it.
            roster.records[0].character =
                i32::try_from(value).map_err(|_| "character index overflow")?;
            roster.resolve_tokens(&mut |_, _| {})?;
        }
        Ok(())
    }
    pub fn activate(&mut self, i: usize) {
        if self.busy && i != 1 {
            return;
        }
        if self.custom.is_some() && !self.character_screen {
            self.custom_activate(i);
            if self.character_screen {
                self.inspected_slot = 0;
            }
            return;
        }
        if self.tutorial_screen {
            match i {
                0 => {
                    let Some(row) = self.tutorial_index else {
                        return;
                    };
                    let Some(id) = tutorial_rows(self.catalog.as_ref())
                        .nth(row)
                        .map(|row| row.id)
                    else {
                        return;
                    };
                    let Some(catalog) = self.catalog.clone() else {
                        self.fail("Selected profile catalog is unavailable".into());
                        return;
                    };
                    let Some(profile_path) = self.profile_path.clone() else {
                        self.fail("Selected profile path is unavailable".into());
                        return;
                    };
                    self.request = Some(Setup {
                        preview: Preview::Scenario(id),
                        difficulty: Difficulty::Easy,
                        character_index: 0,
                        profile_name: self.name.clone(),
                        catalog,
                        profile_path,
                    });
                    self.busy = true;
                }
                1 => self.back(),
                2.. if i < self.count() => {
                    self.tutorial_index = Some(i - 2);
                    self.description_first = 0;
                    self.message = None;
                }
                _ => (),
            }
        } else if self.character_screen {
            match i {
                0 => {
                    if self.custom.is_some()
                        && let Err(e) = self.custom_roster()
                    {
                        self.fail(e);
                        return;
                    }
                    let Some(catalog) = self.catalog.clone() else {
                        self.fail("Selected profile catalog is unavailable".into());
                        return;
                    };
                    let Some(profile_path) = self.profile_path.clone() else {
                        self.fail("Selected profile path is unavailable".into());
                        return;
                    };
                    self.request = Some(Setup {
                        preview: if let Some(c) = &self.custom {
                            Preview::Scenario(
                                c.selected
                                    .and_then(|i| self.catalog.as_ref()?.levels.get(i))
                                    .map(|l| l.id())
                                    .unwrap(),
                            )
                        } else if self.sandbox {
                            Preview::Sandbox
                        } else {
                            let Some(id) = self.scenario_id else {
                                return;
                            };
                            Preview::Scenario(id)
                        },
                        difficulty: [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard]
                            [self.difficulty],
                        character_index: self.character,
                        profile_name: self.name.clone(),
                        catalog,
                        profile_path,
                    });
                    self.busy = true;
                }
                1 => self.back(),
                2 => {
                    if let Err(e) = self.choose_character((self.character + 9) % 10) {
                        self.fail(e);
                        return;
                    }
                    self.description_first = 0;
                }
                3 => {
                    if let Err(e) = self.choose_character((self.character + 1) % 10) {
                        self.fail(e);
                        return;
                    }
                    self.description_first = 0;
                }
                _ => (),
            }
        } else {
            match i {
                0 => {
                    let Some(id) = self.scenario_id else {
                        return;
                    };
                    let unlocked = self
                        .catalog
                        .as_ref()
                        .and_then(|c| c.find(id).map(|i| c.levels[i].unlocked()))
                        .unwrap_or(false);
                    if !unlocked {
                        self.fail("This scenario is locked in the selected profile.".into());
                        return;
                    }
                    if let Err(e) = self.load_roster() {
                        self.fail(e);
                        return;
                    }
                    self.character_screen = true;
                    self.inspected_slot = 0;
                    self.description_first = 0;
                }
                1 => self.back(),
                2..=4 => self.difficulty = i - 2,
                i if i == 5 + self.scenario_rows.len() => self.scroll_campaign_description(-1),
                i if i == 6 + self.scenario_rows.len() => self.scroll_campaign_description(1),
                i if i == 7 + self.scenario_rows.len() => {
                    if let Some(point) = self.pointer_position {
                        self.drag_track(Some(i), point);
                    }
                }
                i if i == 8 + self.scenario_rows.len() => self.scroll_campaign_list(-1),
                i if i == 9 + self.scenario_rows.len() => self.scroll_campaign_list(1),
                i if i == 10 + self.scenario_rows.len() => {
                    if let Some(point) = self.pointer_position {
                        self.drag_track(Some(i), point);
                    }
                }
                5.. if i - 5 < self.scenario_rows.len() => {
                    self.scenario_id = Some(self.scenario_rows[i - 5]);
                    self.description_first = 0;
                    self.message = None;
                }
                _ => (),
            }
        }
    }
    pub fn scroll(&mut self, delta: i32) {
        if self.custom.is_none() && !self.tutorial_screen && !self.character_screen {
            if self.pointer_position.is_some_and(|p| {
                openmt2001::ui_mesh::parent_hit(self.scenario.bounds[8], p, [0.; 2])
            }) {
                self.scroll_campaign_list(delta);
                return;
            }
            self.scroll_campaign_description(delta);
            return;
        }
        if self.custom.is_some()
            && !self.character_screen
            && self.pointer_position.is_some_and(|p| p[0] < 320.)
        {
            let max = self.custom_list_limit();
            if let Some(c) = self.custom.as_mut() {
                c.first = (c.first as i32 + delta).clamp(0, max as i32) as usize;
            }
            return;
        }
        let scenario_text = if !self.tutorial_screen && !self.character_screen {
            self.scenario_record_text(false)
        } else {
            vec![]
        };
        let tutorial_text = if self.tutorial_screen {
            self.tutorial_record_text(false)
        } else {
            vec![]
        };
        let (text, b) = if self.tutorial_screen {
            if self.tutorial_index.is_none() {
                return;
            }
            (&tutorial_text, self.tutorial_panel.bounds[11])
        } else if self.character_screen {
            (
                &self.strings[self.characters[self.biography_character()].description],
                self.character_panel.bounds[68],
            )
        } else {
            (&scenario_text, self.scenario.bounds[24])
        };
        let tab = if self.tutorial_screen {
            &self.tab
        } else {
            &self.scenario_list_tab
        };
        if self.character_screen {
            // Keep the modern wheel convenience consistent with paint capacity.
            if let Ok(layout) = CharacterBiography::new(tab, text, b) {
                self.biography_first
                    .set((self.biography_first.get() as i32 + delta).clamp(
                        0,
                        layout.lines.len().saturating_sub(layout.capacity()) as i32,
                    ) as usize);
            }
            return;
        }
        if self.tutorial_screen {
            if let Ok(layout) = CampaignDescription::child(&self.scenario_list_tab, text, b) {
                self.description_first = layout.wheel(self.description_first, delta);
            }
            return;
        }
        let row_height = SCENARIO_ROW_HEIGHT;
        let lines = wrap_lines(tab, text, b[2] - b[0]);
        if let Ok(lines) = lines {
            let visible = ((b[3] - b[1]) / row_height) as usize;
            self.description_first = (self.description_first as i32 + delta)
                .clamp(0, lines.len().saturating_sub(visible) as i32)
                as usize;
        }
    }
    fn tutorial_list_layout(&self) -> Result<openmt2001::frontend_list::Layout, String> {
        // 49c6ed..49c73f: style0 inset3, Font2, on the original list mesh.
        openmt2001::frontend_list::Layout::from_font_with_insets(
            self.tutorial_panel.bounds[8],
            &self.scenario_list_tab,
            [3., 3.],
        )
    }
    fn scenario_list_layout(&self) -> Result<openmt2001::frontend_list::Layout, String> {
        let mut bounds = self.scenario.bounds[8];
        // 49a730 reserves the scrollbar strip for the ordinary list too.
        bounds[2] -= SCENARIO_LIST_SCROLL[2] - SCENARIO_LIST_SCROLL[0];
        openmt2001::frontend_list::Layout::from_font_with_insets(
            bounds,
            &self.scenario_list_tab,
            [3., 3.],
        )
    }
    pub fn hit(&self, p: [f32; 2]) -> Option<usize> {
        if self.custom.is_some() && !self.character_screen {
            return self.custom_hit(p);
        }
        let inside = |[l, t, r, b]: [f32; 4]| p[0] >= l && p[0] <= r && p[1] >= t && p[1] <= b;
        if self.tutorial_screen {
            for (i, part) in [13, 12].iter().enumerate() {
                if inside(self.tutorial_panel.bounds[*part]) {
                    return Some(i);
                }
            }
            return self
                .tutorial_list_layout()
                .ok()?
                .hit(p, 0, tutorial_rows(self.catalog.as_ref()).count())
                .map(|row| 2 + row);
        } else if self.character_screen {
            for (i, part) in [70, 69, 53, 54].iter().enumerate() {
                if inside(self.character_panel.bounds[*part]) {
                    return Some(i);
                }
            }
        } else {
            if let Some(slider) = picker_scroll_hit(
                SCENARIO_LIST_SCROLL,
                self.scenario_list_limit(),
                8 + self.scenario_rows.len(),
                p,
            ) {
                return Some(slider);
            }
            if let Some(slider) = scenario_scroll_hit(
                self.scenario_description_limit(),
                self.scenario_rows.len(),
                p,
            ) {
                return Some(slider);
            }
            for (i, part) in [26, 25, 19, 18, 17].iter().enumerate() {
                if inside(self.scenario.bounds[*part]) {
                    return Some(i);
                }
            }
            if let Some(row) = self.scenario_list_layout().ok()?.hit(
                p,
                self.scenario_first,
                self.scenario_rows.len(),
            ) {
                return Some(5 + row);
            }
        }
        None
    }
    fn image(&self, out: &mut Vec<Surface>, index: usize, b: [f32; 4]) -> Result<(), String> {
        let mut s = self
            .generic
            .get(index)
            .ok_or("setup texture index")?
            .clone();
        let [l, t, r, b] = b;
        s.quad(
            [[l, t], [l, b], [r, b], [r, t]],
            [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
            [0xffffffff; 4],
        );
        out.push(s);
        Ok(())
    }
    fn draw_tutorial(
        &self,
        renderer: &Renderer,
        selected: Option<usize>,
        pressed: bool,
    ) -> Result<PreparedScene, String> {
        let surfaces = self.tutorial_surfaces(selected, pressed)?;
        renderer.prepare(
            &surfaces.iter().map(Surface::draw).collect::<Vec<_>>(),
            [
                2. / 640.,
                0.,
                0.,
                0.,
                0.,
                -2. / 480.,
                0.,
                0.,
                0.,
                0.,
                1.,
                0.,
                -1.,
                1.,
                0.,
                1.,
            ],
            None,
        )
    }

    fn tutorial_surfaces(
        &self,
        selected: Option<usize>,
        pressed: bool,
    ) -> Result<Vec<Surface>, String> {
        let b = &self.tutorial_panel.bounds;
        let mut surfaces = self.tutorial_panel.base.clone();
        let mut shapes = Surface::solid();
        let mut fonts = self.fonts.clone();
        let mut list_fonts = self.scenario_list_fonts.clone();
        let mut title_fonts = self.title_fonts.clone();
        // 49c970 paints the Tutorial title-area child with a gold 433370
        // rectangle before its text. Vertex order is TL, BL, BR, TR.
        shapes.rect(b[6], TUTORIAL_TITLE_COLORS);
        for part in [8, 11] {
            shapes.rect(b[part], [0xbb000a28; 4]);
        }
        // Original 49c9e8..49ca29 paints both caption backings after the
        // body fills; their reverse-facing mesh quads are layout regions.
        for part in [9, 10] {
            shapes.rect(b[part], [0xff909090, 0xff909090, 0x80909090, 0x80909090]);
        }
        // 49c3b6/49c4a1 construct font4 and font1 style9 caption widgets.
        ui::text_widget_style9(
            &mut title_fonts,
            &self.title_tab,
            &self.strings[1667],
            b[6],
            0xffffffff,
        )?;
        ui::text_widget_style9(&mut fonts, &self.tab, &self.strings[1668], b[9], 0xffffffff)?;
        ui::text(
            &mut fonts,
            &self.tab,
            &self.tutorial_record_text(true),
            b[10],
            true,
            0xffffffff,
        )?;
        let layout = self.tutorial_list_layout()?;
        for (row, tutorial) in tutorial_rows(self.catalog.as_ref()).enumerate() {
            ui::list_highlight(
                &mut shapes,
                layout,
                row,
                self.tutorial_index == Some(row),
                selected == Some(2 + row),
                self.ui_tick,
            );
            let title = match tutorial.record {
                Some(level) => self.record_text(level, true, vec![]),
                None => self.scenario_record_text_at(tutorial.id, true),
            };
            ui::list_text(
                &mut list_fonts,
                &self.scenario_list_tab,
                &title,
                layout,
                row,
            )?;
        }
        if self.tutorial_index.is_some() {
            CampaignDescription::child(
                &self.scenario_list_tab,
                &self.tutorial_record_text(false),
                b[11],
            )?
            .paint(
                &mut list_fonts,
                &self.scenario_list_tab,
                self.description_first,
            )?;
        }
        for (i, part, label, color) in [(0, 13, 1435, [80, 148, 34]), (1, 12, 1439, [175, 6, 6])] {
            ui::button(
                &mut shapes,
                b[part],
                color,
                selected == Some(i),
                pressed && selected == Some(i),
                i == 0 && (self.busy || self.tutorial_index.is_none()),
            )?;
            // 49c260 creates both action captions; 49c2ee selects style 9,
            // centering the glyph extent in the full button rectangle.
            ui::text_widget_style9(
                &mut fonts,
                &self.tab,
                &self.strings[label],
                b[part],
                0xffffffff,
            )?;
        }
        surfaces.push(shapes);
        surfaces.extend(fonts);
        surfaces.extend(list_fonts);
        surfaces.extend(title_fonts);
        // 49c970 visits only the list child's visible range when drawing ticks.
        for row in
            tutorial_tick_rows(self.catalog.as_ref()).filter(|&row| row < layout.visible_rows())
        {
            self.image(
                &mut surfaces,
                TUTORIAL_COMPLETION_TICK,
                tutorial_tick_rect(row),
            )?;
        }
        Ok(surfaces)
    }
    pub fn advance_highlight(&mut self) -> bool {
        if !self.visible || !self.character_screen {
            return false;
        }
        self.highlight.advance();
        true
    }
    fn character_slot_backgrounds(&self, shapes: &mut Surface) {
        let b = &self.character_panel.bounds;
        self.highlight.paint(shapes, b[23]); // SELECTP1: local campaign slot
        // 0x4a8730 paints matching Players/Scenario backings, then three
        // grey gradients. The biography gradient is covered by opaque navy.
        for part in [8, 62] {
            shapes.rect(b[part], [0xbb000a28; 4]);
        }
        for part in [22, 68, 61] {
            shapes.rect(b[part], [0xff909090, 0xff909090, 0x7f909090, 0x7f909090]);
        }
        shapes.rect(b[68], [0xff000a4b; 4]);
        for slot in 0..6 {
            shapes.rect(b[34 - slot], [0xff000a4b; 4]);
            shapes.rect(b[15 + slot], [0xff000a4b; 4]);
        }
        for part in [63, 64] {
            shapes.rect(b[part], [0xff01762f; 4]);
        }
        for part in [65, 66] {
            shapes.rect(b[part], [0xff1b254b; 4]);
        }
    }
    /// An active opponent slot shows its character's name; any other shows the
    /// closed-slot label (language row 0x6db).
    fn opponent_label(&self, slot: usize) -> &[u8] {
        self.roster()
            .and_then(|r| {
                let record = r.records[slot];
                (record.kind != -1).then(|| {
                    self.strings[self.characters[record.character as usize].name].as_slice()
                })
            })
            .unwrap_or(&self.strings[0x6db])
    }
    fn slot_labels(&self) -> Result<Vec<Surface>, String> {
        let mut pages = self.slot_fonts.clone();
        let profile_glyphs = ascii(&String::from_utf8_lossy(&self.name));
        for slot in 0..6 {
            ui::text_widget_style3(
                &mut pages,
                &self.slot_tab,
                if slot == 0 {
                    &profile_glyphs
                } else {
                    self.opponent_label(slot)
                },
                self.character_panel.bounds[34 - slot],
                0xffffffff,
            )?;
        }
        Ok(pages)
    }
    fn scenario_difficulty_labels(&self, fonts: &mut [Surface]) -> Result<(), String> {
        // 499b2e/499c15/499cfc select style 3 for Bronze/Silver/Gold:
        // left inset 2 and vertical centering using the W line height.
        for i in 0..3 {
            ui::text_widget_style3(
                fonts,
                &self.tab,
                &self.strings[0x754 - i],
                self.scenario.bounds[16 - i],
                0xffffffff,
            )?;
        }
        Ok(())
    }

    pub fn draw(
        &self,
        renderer: &Renderer,
        selected: Option<usize>,
        pressed: bool,
    ) -> Result<PreparedScene, String> {
        if self.tutorial_screen {
            return self.draw_tutorial(renderer, selected, pressed);
        }
        let panel = if self.character_screen {
            &self.character_panel
        } else {
            &self.scenario
        };
        let b = &panel.bounds;
        let mut surfaces = panel.base.clone();
        let mut shapes = Surface::solid();
        let mut fonts = self.fonts.clone();
        let mut scenario_list_fonts = self.scenario_list_fonts.clone();
        let mut title_fonts = self.title_fonts.clone();
        let mut slot_labels = vec![];
        let mut images = vec![];
        let mut completion_cups = vec![];
        let mut slider_controls = vec![];
        let title_part = if self.character_screen { 21 } else { 6 };
        shapes.rect(
            b[title_part],
            [0xffffff00, 0xffffff00, 0x80ffff00, 0x80ffff00],
        );
        let mut title = b[title_part];
        title[1] += 3.;
        ui::text(
            &mut title_fonts,
            &self.title_tab,
            &self.strings[if self.character_screen {
                0x756
            } else if self.custom.is_some() {
                2240
            } else {
                0x755
            }],
            title,
            true,
            0xffffffff,
        )?;
        if self.character_screen {
            self.character_slot_backgrounds(&mut shapes);
            for (part, id) in [(22, 0x694), (61, 0x6a7)] {
                let mut r = b[part];
                r[1] += 4.;
                ui::text(
                    &mut fonts,
                    &self.tab,
                    &self.strings[id],
                    r,
                    true,
                    0xffffffff,
                )?;
            }
            slot_labels = self.slot_labels()?;
            for slot in 0..6 {
                let mut tint = b[41 + slot];
                let authored = self.roster().and_then(|r| {
                    let v = r.records[slot];
                    (v.kind != -1).then_some(v.character as usize)
                });
                if slot == 0 || authored.is_some() {
                    let token = authored.unwrap_or(self.character);
                    let c = self.characters[token].color;
                    shapes.rect(
                        tint,
                        [
                            c,
                            c,
                            (c & 0xffffff) | 0x7f000000,
                            (c & 0xffffff) | 0x7f000000,
                        ],
                    );
                    self.image(&mut images, self.characters[token].portrait, b[35 + slot])?;
                    self.image(&mut images, self.characters[token].token, b[47 + slot])?;
                } else {
                    shapes.rect(tint, [0xff909090, 0xff909090, 0x7f909090, 0x7f909090]);
                    tint = b[35 + slot];
                    shapes.rect(tint, [0x7f000000; 4]);
                }
                let difficulty_icon = self
                    .roster()
                    .map(|r| {
                        let record = r.records[slot];
                        if record.kind == 0 {
                            259
                        } else if record.kind == 1 {
                            258
                        } else {
                            257
                        }
                    })
                    .unwrap_or(if slot == 0 { 259 } else { 257 });
                self.image(&mut images, difficulty_icon, b[55 + slot])?;
            }
            // 4a80fe/4a8117: normal, hover and pressed textures for the two arrows.
            for (i, part, texture) in [(2, 53, 97), (3, 54, 101)] {
                let texture = texture
                    + if selected == Some(i) {
                        if pressed { 2 } else { 1 }
                    } else {
                        0
                    };
                self.image(&mut images, texture, b[part])?;
            }
            let c = &self.characters[self.biography_character()];
            shapes.rect(
                b[67],
                [
                    c.color,
                    c.color,
                    (c.color & 0xffffff) | 0x7f000000,
                    (c.color & 0xffffff) | 0x7f000000,
                ],
            );
            let mut r = b[67];
            r[1] += 4.;
            ui::text(
                &mut fonts,
                &self.tab,
                &self.strings[c.name],
                r,
                true,
                0xffffffff,
            )?;
            // Native 4a7e26 creates the biography widget as style0 and
            // 4a7e4b selects font2; 4a7e7e adds one unit between rows.
            let biography = b[68];
            let layout = CharacterBiography::new(
                &self.scenario_list_tab,
                &self.strings[c.description],
                biography,
            )?;
            let first = self.biography_first_for_rows(layout.lines.len());
            layout.paint(&mut scenario_list_fonts, &self.scenario_list_tab, first)?;
            for (part, id) in [(63, 0x64f), (64, 0x757)] {
                ui::section_header(&mut fonts, &self.tab, &self.strings[id], b[part])?;
            }
            ui::text(
                &mut fonts,
                &self.tab,
                &if self.sandbox {
                    self.strings[level_labels(400002).unwrap().0].clone()
                } else {
                    self.scenario_record_text(true)
                },
                b[65],
                true,
                0xffffffff,
            )?;
            ui::text(
                &mut fonts,
                &self.tab,
                &self.strings[0x754 - self.difficulty],
                b[66],
                true,
                0xffffffff,
            )?;
        } else {
            let selected_title = self.scenario_record_text(true);
            for part in [8, 11] {
                shapes.rect(b[part], [0xbb000a28; 4]);
            }
            for (part, label) in [
                (9, self.strings[0x66d].as_slice()),
                (10, selected_title.as_slice()),
            ] {
                shapes.rect(b[part], [0xff909090, 0xff909090, 0x80909090, 0x80909090]);
                let mut r = b[part];
                r[1] += 4.;
                ui::text(&mut fonts, &self.tab, label, r, true, 0xffffffff)?;
            }
            if self.custom.is_some() {
                self.custom_list_draw(&mut shapes, &mut scenario_list_fonts, selected)?;
                self.custom_cups_draw(&mut completion_cups)?;
            }
            let list_layout = self.scenario_list_layout()?;
            for (row, &id) in self
                .scenario_rows
                .iter()
                .enumerate()
                .skip(self.scenario_first)
                .take(list_layout.visible_rows())
                .filter(|_| self.custom.is_none())
            {
                ui::list_highlight(
                    &mut shapes,
                    list_layout,
                    row - self.scenario_first,
                    self.scenario_id == Some(id),
                    selected == Some(5 + row),
                    self.ui_tick,
                );
                ui::list_text(
                    &mut scenario_list_fonts,
                    &self.scenario_list_tab,
                    &self.scenario_record_text_at(id, true),
                    list_layout,
                    row - self.scenario_first,
                )?;
                let completed = self
                    .catalog
                    .as_ref()
                    .and_then(|catalog| {
                        catalog
                            .find(id)
                            .map(|index| catalog.levels[index].completed())
                    })
                    .unwrap_or([false; 3]);
                for (cup, earned) in completed.into_iter().enumerate() {
                    self.image(
                        &mut completion_cups,
                        if earned {
                            293 + cup
                        } else {
                            SCENARIO_CUP_EMPTY
                        },
                        scenario_cup_rect(row - self.scenario_first, cup),
                    )?;
                }
            }
            for (part, id) in [(12, 0x757), (23, 0x75b)] {
                shapes.rect(b[part], [0xff01762f; 4]);
                ui::section_header(&mut fonts, &self.tab, &self.strings[id], b[part])?;
            }
            for i in 0..3 {
                self.image(&mut images, 293 + i, b[22 - i])?;
                self.image(
                    &mut images,
                    if self.difficulty == i { 174 } else { 175 },
                    b[19 - i],
                )?;
            }
            self.scenario_difficulty_labels(&mut fonts)?;
            self.campaign_description()?.paint(
                &mut scenario_list_fonts,
                &self.scenario_list_tab,
                self.description_first,
            )?;
            // Each native list owns an independent live scrollbar, including
            // ordinary campaign catalogs larger than the stock viewport.
            for (bounds, value, maximum, target) in [
                (
                    SCENARIO_INFO_SCROLL,
                    self.description_first,
                    self.scenario_description_limit(),
                    if self.custom.is_some() {
                        5
                    } else {
                        5 + self.scenario_rows.len()
                    },
                ),
                (
                    SCENARIO_LIST_SCROLL,
                    self.custom
                        .as_ref()
                        .map_or(self.scenario_first, |c| c.first),
                    self.custom
                        .as_ref()
                        .map_or_else(|| self.scenario_list_limit(), |_| self.custom_list_limit()),
                    if self.custom.is_some() {
                        8
                    } else {
                        8 + self.scenario_rows.len()
                    },
                ),
            ] {
                ui::Slider {
                    bounds,
                    vertical: true,
                    value: value as f32,
                    range: [0., maximum as f32],
                    pointer: self.pointer_position,
                    pressed: if pressed && selected.is_some_and(|i| i >= target && i <= target + 2)
                    {
                        self.pointer_position
                    } else {
                        None
                    },
                }
                .paint(&mut shapes, &mut slider_controls, &self.generic);
            }
        }
        for (i, part) in if self.character_screen {
            [70, 69]
        } else {
            [26, 25]
        }
        .iter()
        .enumerate()
        {
            let r = b[*part];
            ui::button(
                &mut shapes,
                r,
                if i == 0 { [80, 148, 34] } else { [175, 6, 6] },
                selected == Some(i),
                pressed && selected == Some(i),
                i == 0 && (self.busy || !self.keyboard_enabled(i)),
            )?;
            // Scenario/character action builders 499230 and 49a670 select style 9.
            ui::text_widget_style9(
                &mut fonts,
                &self.tab,
                &self.strings[if i == 1 {
                    1439
                } else if self.character_screen {
                    1440
                } else {
                    1435
                }],
                r,
                0xffffffff,
            )?;
        }
        surfaces.push(shapes);
        surfaces.extend(images);
        surfaces.extend(slider_controls);
        surfaces.extend(fonts);
        surfaces.extend(scenario_list_fonts);
        surfaces.extend(slot_labels);
        // Original 49b380 submits list text through 430b50, then the
        // per-row completion cups through 432e50.
        surfaces.extend(completion_cups);
        surfaces.extend(title_fonts);
        renderer.prepare(
            &surfaces.iter().map(Surface::draw).collect::<Vec<_>>(),
            [
                2. / 640.,
                0.,
                0.,
                0.,
                0.,
                -2. / 480.,
                0.,
                0.,
                0.,
                0.,
                1.,
                0.,
                -1.,
                1.,
                0.,
                1.,
            ],
            None,
        )
    }
}

#[cfg(test)]
mod preferred_flow_tests {
    use super::*;
    /// The panel and registration catalog built from the supplied originals.
    fn supplied() -> (SinglePlayer, openmt2001::level_catalog::Catalog) {
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index =
            openmt2001::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let exe = read("OPENMT2001_EXE");
        let image = openmt2001::pe::PeImage::parse(&exe).unwrap();
        let installer = openmt2001::fixtures::path("PARAMETERS")
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_owned();
        let language = openmt2001::fixtures::path("EXE")
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("US/language/usa");
        let offsets = std::fs::read(language.join("tycoon.off")).unwrap();
        let glyphs = std::fs::read(language.join("tycoon.bin")).unwrap();
        let mut at = 0;
        let rows = offsets
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| {
                let end = at + u16::from_le_bytes(*b) as usize;
                let row = &glyphs[at..end];
                at = end;
                row
            })
            .collect::<Vec<_>>();
        let strings = crate::tooltip::localized_strings(&installer, &rows).unwrap();
        let refs = strings.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let map = openmt2001::fixtures::path("MAP");
        let scripts = map.parent().unwrap().parent().unwrap();
        let catalog = crate::campaign_store::load_catalog(&image, scripts).unwrap();
        let panel = SinglePlayer::new(&index, &archive, &installer, scripts, &refs, &exe).unwrap();
        (panel, catalog)
    }
    #[test]
    #[ignore = "requires original v1.4 Custom scripts, language, fonts and mesh"]
    fn original_custom_entry_and_empire_description_wrap() {
        let (mut panel, catalog) = supplied();
        let scratch = openmt2001::fixtures::ScratchDirectory::new("CUSTOM_PICKER");
        let root = scratch.0.clone();
        let scripts = openmt2001::fixtures::path("MAP")
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_owned();
        panel.open_custom(
            "Player",
            catalog,
            crate::campaign_store::profile_path(&root, b"Player"),
            scripts,
        );
        assert!(!panel.busy);
        assert_eq!(panel.custom.as_ref().unwrap().selected, None);
        let nothing_selected = panel.strings[0x66e].clone();
        assert!(!nothing_selected.is_empty());
        assert_eq!(panel.scenario_record_text(true), nothing_selected);
        assert!(panel.scenario_record_text(false).is_empty());
        assert!(!panel.keyboard_enabled(0));
        let custom = panel.custom.as_ref().unwrap();
        let catalog = panel.catalog.as_ref().unwrap();
        let row = custom
            .rows
            .iter()
            .position(|row| match row {
                custom::Row::Level(i) => catalog.levels[*i].id() == 500000,
                _ => false,
            })
            .unwrap();
        panel.activate(11 + row);
        assert!(panel.message.is_none(), "{:?}", panel.message);
        let (title, text) = panel
            .catalog
            .as_ref()
            .unwrap()
            .levels
            .iter()
            .find(|level| level.id() == 500000)
            .map(|level| match level.labels() {
                openmt2001::level_catalog::Labels::Literal { title, description } => (
                    ascii(&String::from_utf8_lossy(&title)),
                    ascii(&String::from_utf8_lossy(&description)),
                ),
                _ => panic!("custom level without literal labels"),
            })
            .unwrap();
        assert_eq!(panel.scenario_record_text(true), title);
        let description = panel.campaign_description().unwrap();
        let second = description.rows().nth(1).unwrap();
        assert_eq!(second.len(), 37);
        assert!(text.windows(second.len()).any(|run| run == second));
        assert_eq!(description.child[2], panel.scenario.bounds[24][2] - 16.);
        assert_eq!(description.limit(), panel.scenario_description_limit());
    }

    #[test]
    #[ignore = "requires supplied original assets; source-only candidate"]
    fn ordinary_arrows_persist_active_name_and_reopen_isolated() {
        let (mut panel, catalog) = supplied();
        let scratch = openmt2001::fixtures::ScratchDirectory::new("ordinary-token");
        let root = scratch.0.clone();
        let a = crate::campaign_store::profile_path(&root, b"Alice");
        let b = crate::campaign_store::profile_path(&root, b"Bob");
        panel.open(true, "Alice", catalog.clone(), a.clone());
        assert_eq!(panel.character, 0);
        panel.activate(3);
        assert_eq!(panel.character, 1);
        let token_path = crate::menu::preferred_token::path(&root, b"Alice");
        assert_eq!(
            crate::menu::preferred_token::Token::load(&token_path)
                .unwrap()
                .index(),
            1
        );
        // Same typed value consumed by Route::open; model a persisted ordinary-profile choice.
        crate::menu::preferred_token::Token::new(7)
            .unwrap()
            .save(&token_path)
            .unwrap();
        panel.open(false, "Alice", catalog.clone(), a);
        assert_eq!(panel.character, 7);
        panel.open(true, "Bob", catalog, b);
        assert_eq!(panel.character, 0);
        assert_eq!(
            crate::menu::preferred_token::Token::load(&token_path)
                .unwrap()
                .index(),
            7
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Issue #438: the shipped scenarios' players.lua opponents fill
    /// Character Selection, with the human on token 0.
    #[test]
    #[ignore = "requires supplied original assets and scripts"]
    fn shipped_scenarios_show_their_scripted_opponents() {
        let (mut panel, mut catalog) = supplied();
        let scratch = openmt2001::fixtures::ScratchDirectory::new("scripted-opponents");
        let root = scratch.0.clone();
        let profile = crate::campaign_store::profile_path(&root, b"ref");
        let id = |catalog: &openmt2001::level_catalog::Catalog, directory: &[u8]| {
            catalog
                .levels
                .iter()
                .find(|level| level.directory().eq_ignore_ascii_case(directory))
                .unwrap()
                .id()
        };
        // Compete for Sales and Wealthiest by 2000.
        let compete = id(&catalog, b"scenario5");
        let wealthiest = id(&catalog, b"scenario16");
        for scenario in [compete, wealthiest] {
            catalog.unlock(scenario);
        }
        // Token order: CAR BARROW DOG GUN HAT HORSE IRON SHIP SHOE THIMBLE.
        let locked = (-1, None);
        for (scenario, difficulty, human, expected) in [
            (
                compete,
                0,
                0,
                [(0, Some(0)), (1, Some(6)), locked, locked, locked, locked],
            ),
            (
                compete,
                2,
                0,
                [(0, Some(0)), (1, Some(6)), locked, locked, locked, locked],
            ),
            // The human takes token 6, so the opponent moves to token 7.
            (
                compete,
                0,
                6,
                [(0, Some(6)), (1, Some(7)), locked, locked, locked, locked],
            ),
            (
                wealthiest,
                0,
                0,
                [
                    (0, Some(0)),
                    (1, Some(2)),
                    (1, Some(1)),
                    (1, Some(4)),
                    (1, Some(8)),
                    (1, Some(7)),
                ],
            ),
        ] {
            panel.open(false, "ref", catalog.clone(), profile.clone());
            assert!(panel.message.is_none());
            panel.scenario_id = Some(scenario);
            panel.activate(2 + difficulty);
            panel.activate(0);
            assert!(
                panel.character_screen && panel.message.is_none(),
                "{:?}",
                panel.message
            );
            while panel.character != human {
                panel.activate(3);
            }
            let roster = panel.roster().unwrap();
            let shown: Vec<_> = (0..6)
                .map(|slot| (roster.records[slot].kind, panel.participant_character(slot)))
                .collect();
            assert_eq!(
                shown, expected,
                "scenario {scenario} difficulty {difficulty}"
            );
            for (slot, (_, character)) in expected.iter().enumerate().skip(1) {
                let label = match *character {
                    Some(token) => panel.strings[panel.characters[token].name].clone(),
                    None => panel.strings[0x6db].clone(),
                };
                assert_eq!(panel.opponent_label(slot), label);
            }
        }
        // Sandbox registers only the human.
        panel.open(true, "ref", catalog, profile);
        assert!(panel.message.is_none());
        let roster = panel.roster().unwrap();
        assert_eq!(roster.records[0].kind, 0);
        assert!(roster.records[1..].iter().all(|record| record.kind == -1));
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod participant_biography_contract_tests {
    use super::*;
    use winit::event::{DeviceId, ElementState, MouseButton, WindowEvent};
    fn left(menu: &mut crate::menu::Menu, physical: &mut crate::app::ParticipantLeft, down: bool) {
        let event = WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: if down {
                ElementState::Pressed
            } else {
                ElementState::Released
            },
            button: MouseButton::Left,
        };
        let fresh = physical.sample(&event);
        crate::app::route_menu_left(menu, down, fresh);
    }
    /// Real supplied menu/control dispatch and roster data; synthetic nonzero
    /// first-line is explicitly a FIELD contract, not an original wheel flow.
    #[test]
    #[ignore = "requires original assets and supplied patch Essential Custom scripts; no game window"]
    fn supplied_participant_press_child_priority_identity_launch_and_first_line() {
        let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let executable = read("OPENMT2001_EXE");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let parameter = openmt2001::fixtures::path("PARAMETERS");
        let exe = openmt2001::fixtures::path("EXE");
        let scripts = openmt2001::fixtures::path("SCRIPTS");
        let scratch = openmt2001::fixtures::ScratchDirectory::new("BIOGRAPHY_TEST_ROOT");
        let root = scratch.0.clone();
        let assets = crate::menu::Assets::load(
            &index,
            &archive,
            parameter.parent().unwrap().parent().unwrap(),
            &exe.parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("US/language/usa"),
            &scripts,
            root.clone(),
            root.join("saves"),
            &executable,
        )
        .unwrap();
        let mut menu = crate::menu::Menu::new(assets);
        let mut physical = crate::app::ParticipantLeft::default();
        // Enter the real named-profile Main -> SinglePlayer -> Custom route.
        // single_mode intentionally survives as background navigation state.
        menu.participant_test_named_profile("Participant");
        let profile = crate::campaign_store::profile_path(&root, b"Participant");
        crate::menu::preferred_token::Token::new(0)
            .unwrap()
            .save(&crate::menu::preferred_token::path(&root, b"Participant"))
            .unwrap();
        menu.select(Some(2), false);
        menu.activate(); // Main SinglePlayer
        assert!(menu.participant_test_single_mode_background());
        menu.select(Some(3), false);
        menu.activate(); // Custom Scenarios
        assert!(menu.single.visible && !menu.single.character_screen);
        // First authored Custom registration from the supplied patch scripts.
        let id: u32 = 500000;
        assert_eq!(id / 100000, 5);
        let chosen = menu
            .single
            .catalog
            .as_ref()
            .unwrap()
            .find(id)
            .expect("supplied Custom level ID");
        let row = menu
            .single
            .custom
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .position(|row| matches!(row, custom::Row::Level(i) if *i == chosen))
            .expect("supplied level must be an actual Custom menu row");
        menu.select(Some(11 + row), false);
        menu.activate(); // actual authored level row
        menu.select(Some(2), false);
        menu.activate(); // Easy
        menu.select(Some(0), false);
        menu.activate(); // Start -> Character + players.lua
        assert!(menu.single.character_screen && menu.single.visible && !menu.single.busy);
        assert!(
            menu.participant_test_single_mode_background(),
            "real Character route retains SinglePlayer background mode; do not clear it to pass"
        );
        let human = menu.single.character;
        let slot = (1..6)
            .find(|&slot| {
                menu.single
                    .participant_character(slot)
                    .is_some_and(|c| c != human)
            })
            .expect("fixture needs distinct active opponent");
        let other = menu.single.participant_character(slot).unwrap();
        // Keep the supplied font and geometry, but exercise first-line state
        // with invented biography text rather than a particular asset's prose.
        let description = menu.single.characters[other].description;
        menu.single.strings[description] =
            ascii(&"Robin builds tiny gardens beside the river. ".repeat(12));
        let roster_before = menu
            .single
            .custom
            .as_ref()
            .unwrap()
            .roster
            .as_ref()
            .unwrap()
            .records
            .iter()
            .map(|r| (r.kind, r.character))
            .collect::<Vec<_>>();
        let bounds = menu.single.character_panel.bounds[35 + slot];
        let center = |b: [f32; 4]| [(b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5];
        let point = center(bounds);
        assert!(
            menu.single.hit(point).is_none(),
            "fixture must reach real root fallback"
        );
        menu.pointer(point); // motion never selects biography
        assert_eq!(menu.single.inspected_slot, 0);
        left(&mut menu, &mut physical, true); // actual Menu -> root-equivalent fresh Left DOWN
        assert_eq!(menu.single.inspected_slot, slot);
        assert_eq!(menu.single.biography_character(), other);
        assert_eq!(menu.single.character, human);
        left(&mut menu, &mut physical, false);
        // Controlled first-line field, same-slot press must not reset to0.
        let rows = character_biography_lines(
            &menu.single.scenario_list_tab,
            &menu.single.strings[menu.single.characters[other].description],
            menu.single.character_panel.bounds[68][2] - menu.single.character_panel.bounds[68][0],
        )
        .unwrap()
        .len();
        assert!(rows > 1);
        menu.single.biography_first.set(1);
        left(&mut menu, &mut physical, true);
        left(&mut menu, &mut physical, false);
        assert_eq!(menu.single.biography_first.get(), 1);
        assert_eq!(menu.single.biography_first_for_rows(rows), 1);
        menu.single.biography_first.set(rows);
        assert_eq!(
            menu.single.biography_first_for_rows(rows),
            rows,
            "equality is retained"
        );
        menu.single.biography_first.set(rows + 1);
        assert_eq!(
            menu.single.biography_first_for_rows(rows),
            0,
            "only > resets"
        );
        // Right down and modal consumption cannot manufacture a new left edge.
        menu.single.inspected_slot = 0;
        menu.desktop_right_button(true);
        left(&mut menu, &mut physical, true);
        assert_eq!(menu.single.inspected_slot, 0);
        menu.desktop_right_button(false);
        left(&mut menu, &mut physical, true);
        assert_eq!(
            menu.single.inspected_slot, 0,
            "repeated down is not original4"
        );
        left(&mut menu, &mut physical, false);
        left(&mut menu, &mut physical, true);
        left(&mut menu, &mut physical, false);
        assert_eq!(menu.single.inspected_slot, slot);
        // Exact blocker: press reaches panel, release is physically sampled
        // while App's pending gate filters it, keyboard dismissal, next fresh
        // portrait press succeeds. No direct Menu release is delivered.
        menu.single.inspected_slot = 0;
        menu.pending = Some(0);
        left(&mut menu, &mut physical, true); // swallowed pending press
        left(&mut menu, &mut physical, false); // swallowed pending release
        assert_eq!(menu.single.inspected_slot, 0);
        menu.pending = None; // controlled keyboard dismissal; no MouseInput
        assert!(!physical.sample(&WindowEvent::RedrawRequested));
        left(&mut menu, &mut physical, true);
        assert_eq!(menu.single.inspected_slot, slot);
        menu.pending = Some(0);
        left(&mut menu, &mut physical, false); // release after an admitted press, swallowed
        menu.pending = None;
        menu.single.inspected_slot = 0;
        left(&mut menu, &mut physical, true);
        assert_eq!(
            menu.single.inspected_slot, slot,
            "filtered release must release physical history"
        );
        left(&mut menu, &mut physical, false);
        menu.single.inspected_slot = 0;
        menu.pending = Some(0);
        left(&mut menu, &mut physical, true);
        menu.pending = None;
        assert!(!physical.sample(&WindowEvent::RedrawRequested));
        left(&mut menu, &mut physical, true);
        assert_eq!(
            menu.single.inspected_slot, 0,
            "pending-held press cannot become a new edge"
        );
        physical.sample(&WindowEvent::Focused(false));
        menu.cancel_input();
        left(&mut menu, &mut physical, true);
        assert_eq!(
            menu.single.inspected_slot, slot,
            "focus loss resets physical sample"
        );
        left(&mut menu, &mut physical, false);
        menu.single.inspected_slot = 0;
        // A generic child wins even with deliberately overlapping portrait art.
        let child = menu.single.character_panel.bounds[70]; // Start
        let original = menu.single.character_panel.bounds[35 + slot];
        menu.single.character_panel.bounds[35 + slot] = child;
        let child_point = center(child);
        assert!(menu.single.hit(child_point).is_some());
        menu.pointer(child_point);
        left(&mut menu, &mut physical, true);
        assert_eq!(menu.single.inspected_slot, 0);
        physical.sample(&WindowEvent::Focused(false));
        menu.cancel_input(); // cancel release so this child probe cannot launch
        menu.single.character_panel.bounds[35 + slot] = original;
        // Exact portrait edge rule using actual handler; generic-child-free edges.
        for (p, admitted) in [
            ([bounds[0], point[1]], false),
            ([bounds[2], point[1]], false),
            ([point[0], bounds[1]], true),
            ([point[0], bounds[3]], true),
        ] {
            if menu.single.hit(p).is_some() {
                continue;
            } // child priority is separately proved
            menu.single.inspected_slot = 0;
            menu.pointer(p);
            left(&mut menu, &mut physical, true);
            left(&mut menu, &mut physical, false);
            assert_eq!(menu.single.inspected_slot == slot, admitted);
        }
        // Controlled inactive-slot admission: same supplied geometry/character,
        // kind=-1 is the original inactive sentinel (not a natural script claim).
        let kind = menu
            .single
            .custom
            .as_ref()
            .unwrap()
            .roster
            .as_ref()
            .unwrap()
            .records[slot]
            .kind;
        menu.single
            .custom
            .as_mut()
            .unwrap()
            .roster
            .as_mut()
            .unwrap()
            .records[slot]
            .kind = -1;
        menu.single.inspected_slot = 0;
        menu.pointer(point);
        left(&mut menu, &mut physical, true);
        left(&mut menu, &mut physical, false);
        assert_eq!(menu.single.inspected_slot, 0);
        menu.single
            .custom
            .as_mut()
            .unwrap()
            .roster
            .as_mut()
            .unwrap()
            .records[slot]
            .kind = kind;
        menu.single.busy = true;
        left(&mut menu, &mut physical, true);
        left(&mut menu, &mut physical, false);
        assert_eq!(menu.single.inspected_slot, 0);
        menu.single.busy = false;
        menu.pointer(point);
        left(&mut menu, &mut physical, true);
        left(&mut menu, &mut physical, false);
        // Modern wheel convenience consumes inspected text; no original producer claim.
        menu.single.scroll(1);
        assert_eq!(menu.single.biography_character(), other);
        assert_eq!(
            menu.single
                .custom
                .as_ref()
                .unwrap()
                .roster
                .as_ref()
                .unwrap()
                .records
                .iter()
                .map(|r| (r.kind, r.character))
                .collect::<Vec<_>>(),
            roster_before
        );
        menu.select(Some(0), false);
        menu.activate(); // real Menu launch still uses human identity
        assert_eq!(menu.single.request.as_ref().unwrap().character_index, human);
        assert_eq!(
            menu.single.request.as_ref().unwrap().profile_name,
            b"Participant"
        );
        assert_eq!(menu.single.request.as_ref().unwrap().profile_path, profile);
        menu.select(Some(1), false);
        menu.activate(); // actual Menu Back to Custom
        assert!(menu.single.visible && !menu.single.character_screen);
        assert_eq!(menu.single.custom.as_ref().unwrap().selected, None);
        assert!(!menu.single.keyboard_enabled(0));
        menu.select(Some(0), false);
        menu.activate(); // rebuilt picker has no level selected; Start is disabled
        assert!(!menu.single.character_screen);
        assert!(menu.single.request.is_none());
        assert!(matches!(
            menu.single.custom.as_ref().unwrap().rows.get(row),
            Some(custom::Row::Level(i)) if *i == chosen
        ));
        menu.select(Some(11 + row), false);
        menu.activate(); // reselect the authored level in the rebuilt picker
        assert!(menu.single.keyboard_enabled(0));
        menu.select(Some(0), false);
        menu.activate(); // reopen ordinary Character
        assert!(menu.single.character_screen && !menu.single.busy);
        assert_eq!(menu.single.inspected_slot, 0);
        assert_eq!(menu.single.character, human);
        menu.single.inspected_slot = slot;
        menu.single.biography_first.set(1);
        menu.single.activate(3); // real preference write only in owned test root
        assert_eq!(
            menu.single.inspected_slot, 0,
            "arrows return inspection to human"
        );
        assert_eq!(menu.single.character, (human + 1) % 10);
        assert_eq!(
            menu.single.biography_first.get(),
            1,
            "arrow clear also retains first"
        );
    }
}

#[cfg(test)]
mod campaign_description_tests {
    use super::*;

    // Independent, deliberately unequal synthetic advances expose >= versus >,
    // gap0 versus -1, reserved-strip arithmetic, paint insets and clipping.
    fn synthetic_font() -> Vec<u8> {
        let mut tab = vec![0; 4 + 64 * 44];
        tab[..4].copy_from_slice(&64u32.to_le_bytes());
        for glyph in 0..64 {
            let at = 4 + glyph * 44;
            let width: i32 = match glyph {
                0 => 3,
                2 => 4,
                _ => 5,
            };
            tab[at + 32..at + 36].copy_from_slice(&width.to_le_bytes());
            tab[at + 36..at + 40].copy_from_slice(&6i32.to_le_bytes());
        }
        tab
    }
    fn vertices(pages: &[Surface]) -> Vec<[f32; 8]> {
        pages
            .iter()
            .flat_map(|page| page.vertices.iter().copied())
            .collect()
    }
    fn extent(points: &[[f32; 8]]) -> [f32; 4] {
        assert!(!points.is_empty());
        points.iter().fold(
            [
                f32::INFINITY,
                f32::INFINITY,
                f32::NEG_INFINITY,
                f32::NEG_INFINITY,
            ],
            |b, p| {
                [
                    b[0].min(p[0]),
                    b[1].min(p[1]),
                    b[2].max(p[0]),
                    b[3].max(p[1]),
                ]
            },
        )
    }
    #[test]
    fn campaign_description_reserves_strip_insets_and_native_break_boundary() {
        let tab = synthetic_font();
        // Advances 4+2+3 == 9: native >= breaks at the previous space.
        let exact = CampaignDescription::new(&tab, &[1, 0, 2], [0., 0., 31., 24.]).unwrap();
        assert_eq!(exact.offsets, [0, 2, 4]);
        assert_eq!(exact.rows().collect::<Vec<_>>(), [&[1][..], &[2][..]]);
        assert_eq!(exact.child, [0., 0., 15., 24.]);
        assert_eq!(exact.origin, [5., 3.]);
        assert_eq!(exact.visible, 2);
        let wider = CampaignDescription::new(&tab, &[1, 0, 2], [0., 0., 32., 24.]).unwrap();
        assert_eq!(wider.offsets, [0, 4]);
        // Preserve fractional edges until truncation: both budgets truncate9.
        let fractional =
            CampaignDescription::new(&tab, &[1, 0, 2], [0.8, 0.8, 32.2, 24.8]).unwrap();
        assert_eq!(fractional.offsets, exact.offsets);
        assert_eq!(fractional.origin, [5., 3.]);
        assert!(CampaignDescription::new(&tab, &[1], [0., 0., 22., 24.]).is_err());
        assert!(CampaignDescription::new(&tab, &[1], [0., f32::NAN, 31., 24.]).is_err());
        let forced = CampaignDescription::new(&tab, &[1, 60, 78, 2], [0., 0., 100., 24.]).unwrap();
        assert_eq!(forced.offsets, [0, 3, 5]);
        let empty = CampaignDescription::new(&tab, &[], [0., 0., 31., 24.]).unwrap();
        assert_eq!(empty.offsets, [0]);
        assert_eq!(empty.rows().count(), 0);
        assert_eq!(empty.limit(), 0);
    }
    #[test]
    fn campaign_description_paints_same_capacity_and_wheel_track_frontier() {
        let tab = synthetic_font();
        let text: Vec<u8> = (0..21)
            .flat_map(|i| {
                let glyph = if i % 2 == 0 { 1 } else { 2 };
                if i == 20 { vec![glyph] } else { vec![glyph, 0] }
            })
            .collect();
        let layout = CampaignDescription::new(&tab, &text, [0., 0., 31., 24.]).unwrap();
        assert_eq!(layout.rows().count(), 21);
        assert_eq!(layout.visible, 2);
        assert_eq!(layout.limit(), 19);
        assert_eq!(layout.wheel(0, -1), 0);
        assert_eq!(layout.wheel(0, i32::MAX), 19);
        assert_eq!(layout.wheel(19, i32::MIN), 0);
        let track = ui::slider_track(SCENARIO_INFO_SCROLL, true);
        assert_eq!(
            ui::slider_selection(track, track[3], layout.limit() as i32, true),
            19
        );
        let mut pages = vec![Surface::solid(), Surface::solid()];
        layout.paint(&mut pages, &tab, 0).unwrap();
        let p = vertices(&pages);
        assert_eq!(p.len(), 12); // two actual glyph quads, not all21 rows
        assert_eq!(extent(&p[..6]), [4.5, 2.5, 9.5, 8.5]);
        assert_eq!(extent(&p[6..]), [4.5, 14.5, 8.5, 20.5]);
        let mut pages = vec![Surface::solid(), Surface::solid()];
        layout.paint(&mut pages, &tab, 19).unwrap();
        let p = vertices(&pages);
        assert_eq!(p.len(), 12);
        assert_eq!(extent(&p[..6]), [4.5, 2.5, 8.5, 8.5]);
        assert_eq!(extent(&p[6..]), [4.5, 14.5, 9.5, 20.5]);
        // Height exactly divisible by12 retains its original capacity even
        // with the3-unit paint inset; the final row is not silently dropped.
        assert_eq!(
            CampaignDescription::new(&tab, &text, [0., 0., 31., 23.9])
                .unwrap()
                .visible,
            1
        );
    }

    // Original bytes remain external. These Linux-host ignored checks use
    // sha256sum on the bytes actually read, never shell interpolation.
    fn guard(bytes: &[u8], expected: &str) {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut child = Command::new("sha256sum")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("supplied fixture checks require sha256sum");
        child.stdin.take().unwrap().write_all(bytes).unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        assert_eq!(
            std::str::from_utf8(&output.stdout)
                .unwrap()
                .split_whitespace()
                .next(),
            Some(expected)
        );
    }
    fn guarded(path: &Path, expected: &str) -> Vec<u8> {
        let bytes = fs::read(path).unwrap();
        guard(&bytes, expected);
        bytes
    }
    struct Supplied {
        tab: Vec<u8>,
        directory: Vec<u8>,
        archive: Vec<u8>,
        executable: Vec<u8>,
        installer: PathBuf,
        strings: Vec<Vec<u8>>,
    }
    impl Supplied {
        fn read() -> Self {
            let installer = openmt2001::fixtures::path("PARAMETERS")
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .to_path_buf();
            let tab = guarded(
                &installer.join("Standard/fonts/tahoma11noantip.tab"),
                "0bb10874f0ccac54cb6bfba360aecb713c870d9b74325beb36404a0b683f1976",
            );
            // Explicit patched language directory: the old installer row1961
            // is different. Reject it instead of blessing an unrelated string.
            let language = openmt2001::fixtures::path("SCENARIO_LANGUAGE");
            let off = guarded(
                &language.join("tycoon.off"),
                "54a2c8adf44e37138bcaf36bf9c9218e0543880e308a0b9cc9a883ee98265b4d",
            );
            let bin = guarded(
                &language.join("tycoon.bin"),
                "4d5e302035f3579d2c0cb8cd35a58abae5ea6d8159e6c3661bef091fedff6c38",
            );
            assert_eq!(off.len() % 2, 0);
            let mut at = 0;
            let strings = off
                .as_chunks::<2>()
                .0
                .iter()
                .map(|n| {
                    let end = at + usize::from(u16::from_le_bytes(*n));
                    let row = bin.get(at..end).unwrap().to_vec();
                    at = end;
                    row
                })
                .collect::<Vec<_>>();
            assert_eq!(at, bin.len());
            let executable = guarded(
                &openmt2001::fixtures::path("EXE"),
                "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
            );
            let directory = fs::read(openmt2001::fixtures::path("ARCHIVE_DIR")).unwrap();
            let archive = fs::read(openmt2001::fixtures::path("ARCHIVE_BIN")).unwrap();
            let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
            for (name, hash) in [
                (
                    "gamedata2\\brand_new_panels\\SP_Scenario_V2.tm",
                    "3eaa5eb0db10b0cd8ad7439818d7fda5219e25373bf615aea505d024ebf66792",
                ),
                (
                    "gamedata2\\font640\\textures.gtd",
                    "21ed8e328fc95d98eb8cf6f99927d2dc28bd7b3bd309b67bbfbbec52f9be5912",
                ),
                (
                    "gamedata2\\GenericTextures640\\textures.gtd",
                    "10a278bd4ed76076f5b517069f1c8a96ddc7a8b3bb282ff8998842fa8beb88f4",
                ),
            ] {
                let entry = index.find(name).unwrap();
                guard(
                    &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
                    hash,
                );
            }
            Self {
                tab,
                directory,
                archive,
                executable,
                installer,
                strings,
            }
        }
        fn panel(&self) -> SinglePlayer {
            let index = ArchiveIndex::parse(&self.directory, self.archive.len() as u64).unwrap();
            let refs = self.strings.iter().map(Vec::as_slice).collect::<Vec<_>>();
            let mut panel = SinglePlayer::new(
                &index,
                &self.archive,
                &self.installer,
                Path::new(""),
                &refs,
                &self.executable,
            )
            .unwrap();
            // Supplied-component render only: no catalog/script/profile IO,
            // launch or authored progress claim. Production draw uses real assets.
            panel.visible = true;
            panel.scenario_rows = vec![200003];
            panel.scenario_id = Some(200003);
            panel.difficulty = 1;
            panel
        }
    }
    #[test]
    #[ignore = "requires original Tutorial mesh, fonts, language and executable"]
    fn original_tutorial_layout_wrap_and_palette() {
        let supplied = Supplied::read();
        let mut panel = supplied.panel();
        panel.tutorial_screen = true;
        panel.tutorial_index = Some(0);
        let b = panel.tutorial_panel.bounds[11];
        let id = level_labels(crate::scenarios::TUTORIALS[0].id).unwrap().1;
        let layout =
            CampaignDescription::child(&panel.scenario_list_tab, &panel.strings[id], b).unwrap();
        println!(
            "Tutorial list {:?}, description {b:?}, wrap {}, rows {:?}",
            panel.tutorial_panel.bounds[8],
            b[2] - b[0] - 6.,
            layout
                .rows()
                .map(|row| row.iter().map(|b| char::from(b + 32)).collect::<String>())
                .collect::<Vec<_>>()
        );
        // The player's own description wraps into these two rows.
        let rows = layout.rows().collect::<Vec<_>>();
        assert_eq!(
            rows.iter().map(|row| row.len()).collect::<Vec<_>>(),
            [41, 25]
        );
        assert_eq!(rows.join(&0), panel.strings[id]);
        let image = PeImage::parse(&supplied.executable).unwrap();
        for (address, color) in [
            (0x536294, openmt2001::frontend_list::SELECTED_COLOR),
            (
                0x5362ac,
                openmt2001::frontend_list::HOVER_COLOR | 0xff000000,
            ),
        ] {
            assert_eq!(
                u32::from_le_bytes(image.at(address, 4).unwrap().try_into().unwrap()),
                color
            );
        }
        assert_eq!(panel.tutorial_list_layout().unwrap().pitch, 12.);
        let surfaces = panel.tutorial_surfaces(Some(3), false).unwrap();
        assert!(surfaces.iter().any(|surface| !surface.vertices.is_empty()));
    }

    #[test]
    #[ignore = "requires SHA-pinned original assets, patched language and sha256sum"]
    fn supplied_starting_out_description_offsets_paint_and_scroll() {
        let supplied = Supplied::read();
        let mut panel = supplied.panel();
        let text = &supplied.strings[1961];
        assert_eq!(text.len(), 256);
        assert_eq!(panel.scenario_record_text(false), *text);
        assert_eq!(
            level_labels(crate::scenarios::CAMPAIGN[0].id),
            Some((1960, 1961))
        );
        assert_eq!(panel.scenario_list_tab, supplied.tab);
        let original_bounds = panel.scenario.bounds[24];
        assert_eq!(original_bounds, [334.33594, 201.953, 604.44995, 396.0419]);
        let index =
            ArchiveIndex::parse(&supplied.directory, supplied.archive.len() as u64).unwrap();
        let payload = |name| {
            let e = index.find(name).unwrap();
            &supplied.archive[e.offset as usize..(e.offset + e.length) as usize]
        };
        let font = TextureSet::parse(payload("gamedata2\\font640\\textures.gtd")).unwrap();
        assert_eq!(
            panel.slot_tab,
            fs::read(
                supplied
                    .installer
                    .join("Standard/fonts/tahoma10bldnoantip.tab")
            )
            .unwrap()
        );
        for (actual, original) in panel.slot_fonts.iter().zip(&font.textures[6..8]) {
            // #712: compare with stored archive texels, without another conversion.
            assert_eq!(actual.pixels, original.texels);
        }
        assert_eq!(panel.scenario_list_fonts.len(), 2);
        for (actual, original) in panel.scenario_list_fonts.iter().zip(&font.textures[4..6]) {
            // #712: retain the cached record when constructing expected geometry.
            let expected = Surface::from_cached_texture(original);
            assert_eq!(
                (actual.width, actual.height, &actual.pixels),
                (expected.width, expected.height, &expected.pixels)
            );
        }
        let generic =
            TextureSet::parse(payload("gamedata2\\GenericTextures640\\textures.gtd")).unwrap();
        assert_eq!(generic.textures[105].width, 16);
        assert_eq!(SCENARIO_INFO_SCROLL[2] - SCENARIO_INFO_SCROLL[0], 16.);
        let layout = panel.campaign_description().unwrap();
        assert_eq!(layout.offsets, [0, 31, 67, 108, 148, 181, 217, 257]);
        assert_eq!(
            layout.rows().map(<[u8]>::len).collect::<Vec<_>>(),
            [30, 35, 40, 39, 32, 35, 39]
        );
        assert_eq!(layout.origin, [339., 204.]);
        assert_eq!(layout.visible, 16);
        assert_eq!(layout.limit(), 0);
        assert_eq!(panel.scenario_description_limit(), 0);
        assert_eq!(super::scenario_scroll_hit(0, 1, [596., 210.]), None);
        let mut pages = panel.scenario_list_fonts.clone();
        layout.paint(&mut pages, &supplied.tab, 0).unwrap();
        let actual = vertices(&pages);
        assert_eq!(actual.len(), 1248);
        assert_eq!(extent(&actual), [338.5, 205.5, 585.5, 290.5]);
        let bounds = extent(&actual);
        assert!(bounds[0] >= 338.5 && bounds[2] <= layout.child[2]);
        assert!(bounds[1] >= 203.5 && bounds[3] <= layout.child[3]);
        // Compare the first row against the real production ui::text renderer,
        // independent of the layout helper's row iterator/origin calculation.
        let mut first = panel.scenario_list_fonts.clone();
        ui::text(
            &mut first,
            &supplied.tab,
            &text[..30],
            [339., 204., 588.44995, 396.0419],
            false,
            0xffffffff,
        )
        .unwrap();
        assert_eq!(vertices(&first).len(), 144);
        assert_eq!(extent(&vertices(&first)), [338.5, 205.5, 544.5, 218.5]);
        for (actual, expected) in pages.iter().zip(&first) {
            assert_eq!(
                &actual.vertices[..expected.vertices.len()],
                expected.vertices.as_slice()
            );
        }
        panel.scroll(i32::MAX);
        assert_eq!(panel.description_first, 0);
        // Full-height supplied descriptions naturally fit. Explicitly shrink
        // only this test component to24px: real rows, synthetic overflow viewport.
        panel.scenario.bounds[24][3] = original_bounds[1] + 24.;
        assert_eq!(panel.scenario_description_limit(), 5);
        panel.scroll(i32::MAX);
        assert_eq!(panel.description_first, 5);
        let tail = panel.campaign_description().unwrap();
        assert_eq!(
            tail.rows().skip(5).map(<[u8]>::len).collect::<Vec<_>>(),
            [35, 39]
        );
        let mut pages = panel.scenario_list_fonts.clone();
        tail.paint(&mut pages, &supplied.tab, 5).unwrap();
        assert_eq!(vertices(&pages).len(), 378);
        assert_eq!(
            extent(&vertices(&pages)),
            [338.5, 205.5, 576.5, tail.child[3] - 0.5]
        );
        panel.scroll(i32::MIN);
        assert_eq!(panel.description_first, 0);
        assert!(panel.drag_track(Some(8), [596., 377.])); // one row: base6+track2
        assert_eq!(panel.description_first, 5);
        panel.scenario.bounds[24] = original_bounds;
        panel.scroll(0);
        assert_eq!(panel.description_first, 0);
        assert!(panel.request.is_none() && panel.profile_path.is_none() && panel.catalog.is_none());
        assert_eq!(panel.scenario_rows, [200003]);
        assert_eq!(panel.difficulty, 1);
    }

    #[test]
    #[cfg(feature = "capture")]
    #[ignore = "requires SHA-pinned supplied assets and offscreen GPU"]
    fn capture_starting_out_description_component() {
        let supplied = Supplied::read();
        let mut panel = supplied.panel();
        let output = openmt2001::fixtures::scratch("DESCRIPTION_CAPTURE_DIR");
        assert!(output.is_dir());
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let prepared = panel.draw(&renderer, None, false).unwrap();
        crate::capture_test::capture_standalone(
            &renderer,
            &prepared,
            output
                .join("starting-out-medium-description.png")
                .to_str()
                .unwrap(),
        );
        panel.scenario.bounds[24][3] = panel.scenario.bounds[24][1] + 24.;
        panel.scroll(i32::MAX);
        assert_eq!(panel.description_first, 5);
        let prepared = panel.draw(&renderer, None, false).unwrap();
        crate::capture_test::capture_standalone(
            &renderer,
            &prepared,
            output
                .join("starting-out-synthetic-viewport-tail.png")
                .to_str()
                .unwrap(),
        );
        assert!(panel.request.is_none() && panel.profile_path.is_none());
    }
}

// Inert resources for CPU input routing; never rendered or played.
#[cfg(test)]
impl SinglePlayer {
    pub fn routing_test_fixture() -> Self {
        Self {
            notices: Vec::new(),
            custom: Default::default(),
            scenario: Panel {
                base: Default::default(),
                bounds: Default::default(),
            },
            tutorial_panel: Panel {
                base: Default::default(),
                bounds: Default::default(),
            },
            character_panel: Panel {
                base: Default::default(),
                bounds: Default::default(),
            },
            highlight: Default::default(),
            generic: Default::default(),
            characters: Default::default(),
            fonts: Default::default(),
            tab: Default::default(),
            scenario_list_fonts: Default::default(),
            scenario_list_tab: Default::default(),
            slot_fonts: Default::default(),
            slot_tab: Default::default(),
            title_fonts: Default::default(),
            title_tab: Default::default(),
            strings: Default::default(),
            visible: Default::default(),
            character_screen: Default::default(),
            tutorial_screen: Default::default(),
            sandbox: Default::default(),
            difficulty: Default::default(),
            scenario_id: Default::default(),
            scenario_rows: Default::default(),
            scenario_first: 0,
            tutorial_index: Default::default(),
            character: Default::default(),
            inspected_slot: Default::default(),
            biography_first: Default::default(),
            name: Default::default(),
            catalog: Default::default(),
            scripts_root: Default::default(),
            roster: Default::default(),
            profile_path: Default::default(),
            request: Default::default(),
            busy: Default::default(),
            message: Default::default(),
            description_first: Default::default(),
            pointer_position: Default::default(),
            ui_tick: Default::default(),
        }
    }
}

#[cfg(test)]
impl SinglePlayer {
    pub(crate) fn catalog_test_fixture() -> Self {
        let mut picker = Self::routing_test_fixture();
        picker.scenario.bounds = vec![[0.; 4]; 26];
        picker.scenario.bounds[8] = [220., 100., 450., 250.];
        picker.scenario.bounds[24] = [220., 270., 500., 400.];
        picker.scenario_list_tab = ui::synthetic_text_font(6, 10);
        picker.scenario_list_fonts = vec![Surface::solid()];
        picker.strings = vec![vec![]; 2300];
        picker.strings[0] = (0..95).collect();
        picker
    }
}
