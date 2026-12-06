use super::*;
use std::path::Path;

/// A Load menu over `profile`'s V2 saves and `imports`, with no assets.
fn synthetic_load(root: &Path, profile: &Path, imports: &Path) -> Load {
    let mut bounds = vec![[0.; 4]; 25];
    bounds[8] = [20., 40., 300., 327.];
    Load {
        base: Vec::new(),
        info_layout: openmt2001::frontend_list::Layout::new([338., 287., 588., 379.], 12., 3.)
            .unwrap(),
        bounds,
        fonts: Vec::new(),
        tab: Vec::new(),
        list_fonts: Vec::new(),
        list_tab: Vec::new(),
        list_layout: openmt2001::frontend_list::Layout::new([20., 40., 284., 302.], 11., 3.)
            .unwrap(),
        description_fonts: Vec::new(),
        description_tab: Vec::new(),
        slider_textures: Vec::new(),
        title_fonts: Vec::new(),
        title_tab: Vec::new(),
        strings: Vec::new(),
        level_text: LevelTextCatalog::default(),
        directories: vec![profile.join("saves"), imports.to_path_buf()],
        app_root: root.to_path_buf(),
        import_directory: imports.to_path_buf(),
        campaign_filename: None,
        profile_root: profile.to_path_buf(),
        entries: Vec::new(),
        chosen: None,
        first: 0,
        description_first: 0,
        over_description: false,
        pointer_position: None,
        ui_tick: 0,
        visible: false,
        busy: false,
        request: None,
        notices: Vec::new(),
        message: None,
        delete_confirmation: None,
        refusal_messages: refusal::Messages::default(),
        refusal_prompt: None,
        prompt_keys: Default::default(),
    }
}

#[test]
fn mixed_case_load_rows_target_the_displayed_file_after_refresh() {
    let scratch_root = openmt2001::fixtures::ScratchDirectory::new("LOAD_ORDER");
    let root = scratch_root.0.clone();
    let profile = root.join("profile");
    let imports = root.join("imports");
    fs::create_dir_all(&imports).unwrap();
    let mut bytes = Vec::new();
    for word in [0x2000u32, 16, 7, 12, 100, 3, u32::MAX, 0] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    for name in ["cherry", "apple", "_x", "Banana", "1a"] {
        crate::save_menu::write_target(
            &profile,
            &crate::save_menu::Target::NewName(name.into()),
            &bytes,
        )
        .unwrap();
    }
    // Imports and profile slots interleave by filename, not directory path.
    // Identical names in distinct directories still have distinct targets.
    for name in ["aardvark", "apple"] {
        fs::write(imports.join(format!("{name}.sav")), &bytes).unwrap();
    }
    let mut load = synthetic_load(&root, &profile, &imports);
    load.open();
    assert!(load.message.is_none());
    let mut expected = vec![
        profile.join("saves/1a.sav"),
        imports.join("aardvark.sav"),
        imports.join("apple.sav"),
        profile.join("saves/apple.sav"),
        profile.join("saves/Banana.sav"),
        profile.join("saves/cherry.sav"),
        profile.join("saves/_x.sav"),
    ];
    for pass in 0..2 {
        assert_eq!(
            load.entries.iter().map(|e| &e.path).collect::<Vec<_>>(),
            expected.iter().collect::<Vec<_>>()
        );
        assert_eq!(load.chosen, None);
        for (row, path) in expected.iter().enumerate() {
            assert_eq!(
                load.entries[row].name,
                path.file_stem().unwrap().to_str().unwrap()
            );
            let index = load
                .hit([30., 45. + row as f32 * load.list_layout.pitch])
                .unwrap();
            load.activate(index);
            assert_eq!(load.chosen, Some(row));
            load.activate(0);
            assert_eq!(load.request.as_ref(), Some(path));
            // The original shows no loading caption while the save loads.
            assert!(load.busy && load.message.is_none());
            load.busy = false;
        }
        if pass == 0 {
            // Delete on an imported original save is inert: no prompt and no
            // invented "read-only" caption.
            load.activate(3 + 1); // aardvark
            load.activate(2);
            assert!(load.delete_confirmation.is_none() && load.message.is_none());
            load.activate(3 + 4); // Banana
            load.activate(2);
            assert_eq!(load.delete_confirmation.as_deref(), Some("Banana.sav"));
            load.activate(0); // Confirm and refresh
            assert!(!profile.join("saves/Banana.sav").exists());
            assert!(load.request.is_none());
            expected.remove(4);
        }
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn accented_save_names_reach_the_list_and_delete_prompt_as_code_page_text() {
    let scratch_root = openmt2001::fixtures::ScratchDirectory::new("LOAD_ACCENT");
    let root = scratch_root.0.clone();
    let profile = root.join("profile");
    let imports = root.join("imports");
    fs::create_dir_all(&imports).unwrap();
    let mut bytes = Vec::new();
    for word in [0x2000u32, 16, 7, 12, 100, 3, u32::MAX, 0] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    crate::save_menu::write_target(
        &profile,
        &crate::save_menu::Target::NewName("Caf\u{e9}".into()),
        &bytes,
    )
    .unwrap();
    let mut load = synthetic_load(&root, &profile, &imports);
    // A row 0 shaped like the US one: ASCII onto itself, 0xc0..=0xff onto
    // glyphs 112..=175.
    let row0: Vec<u8> = (32..=255u8)
        .map(|byte| match byte {
            0xc0..=0xff => byte - 0xc0 + 112,
            32..=126 => byte - 32,
            _ => 0,
        })
        .collect();
    load.strings = vec![vec![]; 0x661];
    load.strings[0] = row0.clone();
    load.strings[0x660] = b"Erase %s?".iter().map(|b| b - 32).collect();
    load.open();
    // 494ac0 lists the stem like the Save list does: its code-page bytes
    // drawn through row 0, so the é is a glyph rather than `?`.
    assert_eq!(load.entries[0].name, "Caf\u{e9}");
    let glyphs =
        |text: &[u8]| -> Vec<u8> { text.iter().map(|&b| row0[usize::from(b - 32)]).collect() };
    assert_eq!(
        load.name_glyphs(&[], &load.entries[0].name),
        glyphs(b"Caf\xe9")
    );
    // 4950f0 passes the same bytes to the Delete prompt.
    load.delete_confirmation = Some("Caf\u{e9}.sav".into());
    let dialog = load.generic_prompt().unwrap();
    assert_eq!(
        dialog.paragraphs(&load.strings).unwrap()[0],
        glyphs(b"Erase Caf\xe9?")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn both_load_scrollbars_follow_the_held_pointer_outside_the_track() {
    let mut load = synthetic_load(
        Path::new("unused"),
        Path::new("unused"),
        Path::new("unused"),
    );
    load.visible = true;
    load.bounds[21] = [338., 287., 604., 379.];
    load.description_tab = ui::synthetic_text_font(6, 10);
    load.strings = vec![Vec::new(); 2002];
    load.strings[2001] = [33, 60, 78].repeat(24);
    load.entries = (0..40)
        .map(|i| Entry {
            path: PathBuf::new(),
            name: format!("Slot{i}"),
            metadata: Ok([300005, 0, 0, 0]),
            modified: None,
            writable_id: None,
        })
        .collect();
    load.chosen = Some(0);
    for (index, bounds, maximum) in [
        (0, LIST_SCROLL, 41 - load.list_layout.visible_rows()),
        (
            1,
            INFO_SCROLL,
            load.info_rows() + 1 - load.info_layout.visible_rows(),
        ),
    ] {
        assert!(maximum > 1);
        let track = ui::slider_track(bounds, true);
        let point = [(track[0] + track[2]) / 2., (track[1] + track[3]) / 2.];
        let first = |load: &Load| {
            if index == 0 {
                load.first
            } else {
                load.description_first
            }
        };
        let origin = load.hit(point);
        assert!(load.is_scroll_track(origin));
        load.drag_track(origin, point);
        let middle = ui::slider_selection(track, point[1], maximum as i32, true) as usize;
        assert_eq!(first(&load), middle, "press samples before release");
        assert!(middle > 0 && middle < maximum);
        load.drag_track(origin, [700., track[3] + 50.]);
        assert_eq!(first(&load), maximum, "held drag clamps outside the track");
        load.drag_track(origin, [-50., track[1] - 50.]);
        assert_eq!(first(&load), 0);
        load.drag_track(origin, point);
        load.pointer([700., -50.]);
        assert_eq!(
            first(&load),
            middle,
            "pointer tracking alone does not resample"
        );
        assert!(!load.drag_track(None, [700., 700.]));
        assert_eq!(
            first(&load),
            middle,
            "a held press outside a track cannot start a drag"
        );
        let arrow = 3 + load.entries.len() + index * 3 + 1;
        assert!(!load.drag_track(Some(arrow), point));
        load.activate(arrow);
        assert_eq!(
            first(&load),
            middle + 1,
            "arrow activation still moves one row"
        );
    }
    load.entries.truncate(1);
    load.first = 0;
    load.description_first = 0;
    load.strings[2001] = vec![33];
    for bounds in [LIST_SCROLL, INFO_SCROLL] {
        let origin = load.hit([bounds[0] + 8., bounds[1] + 30.]);
        assert!(!load.drag_track(origin, [700., 700.]));
        assert_eq!((load.first, load.description_first), (0, 0));
    }
}

#[test]
fn load_final_scroll_step_and_pointer_bins_include_the_empty_bottom_slot() {
    let mut load = synthetic_load(
        Path::new("unused"),
        Path::new("unused"),
        Path::new("unused"),
    );
    load.visible = true;
    assert_eq!(load.list_layout.visible_rows(), 23);
    for (rows, maximum) in [(0, 0), (22, 0), (23, 1), (24, 2), (40, 18)] {
        load.entries = (0..rows)
            .map(|i| Entry {
                path: PathBuf::new(),
                name: format!("Slot{i}"),
                metadata: Err("synthetic row".into()),
                modified: None,
                writable_id: None,
            })
            .collect();
        load.scroll(100);
        assert_eq!(load.first, maximum);
        if maximum > 0 {
            assert_eq!(load.hit([40., 286.]), None);
            assert_eq!(load.hit([40., 275.]), Some(3 + rows - 1));
        }
        load.scroll(-100);
        assert_eq!(load.first, 0);
        for _ in 0..maximum + 2 {
            load.activate(3 + rows + 1);
        }
        assert_eq!(load.first, maximum);
        let origin = Some(3 + rows + 2);
        for y in 113..=364 {
            load.drag_track(origin, [311., y as f32]);
            let expected = (((y - 113) as usize * (maximum + 1)) / 251).min(maximum);
            assert_eq!(load.first, expected, "rows={rows}, y={y}");
        }
    }
}

#[test]
fn load_held_scroll_track_bevel_survives_pointer_leave_and_resets_on_release() {
    let mut load = synthetic_load(
        Path::new("unused"),
        Path::new("unused"),
        Path::new("unused"),
    );
    let tab = ui::synthetic_text_font(6, 10);
    load.tab = tab.clone();
    load.list_tab = tab.clone();
    load.description_tab = tab.clone();
    load.title_tab = tab;
    load.fonts = vec![ui::Surface::solid(); 2];
    load.list_fonts = load.fonts.clone();
    load.description_fonts = load.fonts.clone();
    load.title_fonts = load.fonts.clone();
    load.slider_textures = vec![ui::Surface::solid(); 109];
    load.strings = vec![Vec::new(); 0x700];
    load.entries = (0..40)
        .map(|i| Entry {
            path: PathBuf::new(),
            name: format!("Slot{i}"),
            metadata: Err("synthetic row".into()),
            modified: None,
            writable_id: None,
        })
        .collect();
    // Painting also visits the metadata fields and action buttons.
    for bounds in &mut load.bounds {
        if *bounds == [0.; 4] {
            *bounds = [340., 287., 588., 310.];
        }
    }
    for (i, part) in [22, 23, 24].into_iter().enumerate() {
        let left = 340. + i as f32 * 80.;
        load.bounds[part] = [left, 400., left + 70., 425.];
    }
    load.pointer_position = Some([700., 700.]);
    let origin = Some(3 + load.entries.len() + 2);
    for (pressed, origin, edges) in [
        (true, origin, [0xff104790, 0xff90c0e0]),
        (false, origin, [0xff90c0e0, 0xff104790]),
        (true, None, [0xff90c0e0, 0xff104790]),
    ] {
        let surfaces = load.surfaces(None, pressed, origin, 255).unwrap();
        let rects = crate::save_dialog::solid_rects(&surfaces[1]);
        assert_eq!(rects[0].1, 0xcc183088);
        assert_eq!(rects[1].1, 0xff1067cf);
        assert!(rects[2..5].iter().all(|(_, c)| *c == edges[0]));
        assert!(rects[5..8].iter().all(|(_, c)| *c == edges[1]));
    }
}

#[test]
fn held_load_rows_refresh_details_and_preserve_import_guards() {
    let root = Path::new("unused");
    let mut load = synthetic_load(root, root, root);
    load.visible = true;
    load.entries = (0..2)
        .map(|row| Entry {
            path: PathBuf::from(format!("{row}.sav")),
            name: format!("Save {row}"),
            metadata: Ok([300001 + row, row, 100, 0]),
            modified: None,
            writable_id: (row == 0).then(|| "0.sav".into()),
        })
        .collect();
    let point = |row: usize| [30., 45. + row as f32 * 14.];
    assert!(!load.generic_button_enabled(0));
    assert!(!load.generic_button_enabled(2));
    // The Menu's held service uses the live pointer, independently of the
    // press origin. Every preview/action reads the same chosen row.
    assert_eq!(load.hit(point(0)), Some(3));
    assert!(load.held_pointer(Some(3), point(0)));
    assert_eq!(load.chosen, Some(0));
    assert!(load.generic_button_enabled(0) && load.generic_button_enabled(2));
    load.description_first = 4;
    load.message = Some("previous failure".into());
    assert!(load.held_pointer(Some(3), point(1)));
    assert_eq!(load.chosen, Some(1));
    assert_eq!(
        load.entries[load.chosen.unwrap()].metadata,
        Ok([300002, 1, 100, 0])
    );
    assert_eq!(load.description_first, 0);
    assert!(load.message.is_none());
    assert!(load.generic_button_enabled(0));
    assert!(!load.generic_button_enabled(2), "imports stay read-only");
    assert!(!load.held_pointer(Some(3), [30., 326.]));
    assert!(!load.held_pointer(Some(3), [-50., -50.]));
    assert_eq!(load.chosen, Some(1));
    load.busy = true;
    assert!(!load.held_pointer(Some(3), point(0)));
    load.busy = false;
    load.delete_confirmation = Some("0.sav".into());
    assert!(!load.held_pointer(Some(3), point(0)));
    load.delete_confirmation = None;
    // A retained scrollbar track cannot turn into row selection.
    assert!(!load.held_pointer(Some(3 + load.entries.len() + 2), point(0)));
    assert_eq!(load.chosen, Some(1));
    load.activate(2);
    assert!(load.delete_confirmation.is_none());
    load.activate(0);
    assert_eq!(load.request, Some(PathBuf::from("1.sav")));
}

#[test]
fn load_held_scroll_arrows_repeat_pause_clamp_and_stay_inert_without_overflow() {
    use crate::menu::{PickerControl, PickerInput};
    let root = Path::new("unused");
    let mut load = synthetic_load(root, root, root);
    load.visible = true;
    load.entries = (0..30)
        .map(|i| Entry {
            path: PathBuf::from(format!("{i}.sav")),
            name: format!("Slot{i}"),
            metadata: Err("synthetic row".into()),
            modified: None,
            writable_id: None,
        })
        .collect();
    let maximum = load.scroll_maximum(0);
    assert_eq!(maximum, 8);
    let up = 3 + load.entries.len();
    let down = up + 1;
    let track = up + 2;
    assert!(load.scroll_arrow(up));
    assert!(load.scroll_arrow(down));
    assert!(!load.scroll_arrow(track));
    assert!(!load.scroll_arrow(0));
    assert!(!load.scroll_arrow(3));
    assert!(!load.scroll_arrow(up + 3)); // info list does not scroll

    // Prompts, busy state, and hidden state disable scroll arrows.
    load.delete_confirmation = Some("0.sav".into());
    assert!(!load.scroll_arrow(down));
    load.delete_confirmation = None;
    load.busy = true;
    assert!(!load.scroll_arrow(down));
    load.busy = false;
    load.visible = false;
    assert!(!load.scroll_arrow(down));
    load.visible = true;

    let mut picker = PickerInput::default();
    let target = |load: &Load, hit: Option<usize>| {
        hit.and_then(|i| {
            load.scroll_arrow_bar(i)
                .map(|bar| ((13u8, i), PickerControl::ScrollArrow(bar)))
        })
    };
    let sample = |load: &mut Load, picker: &mut PickerInput, hit: Option<usize>, service: bool| {
        let tgt = target(load, hit);
        if let Some((_, i)) = picker.sample_target(tgt, service, !service) {
            load.activate(i);
            true
        } else {
            false
        }
    };

    // First step on press (count 0 -> 1).
    assert!(sample(&mut load, &mut picker, Some(down), false));
    assert_eq!(load.first, 1);
    // Counts 1..=4 skip.
    for _ in 1..=4 {
        assert!(!sample(&mut load, &mut picker, Some(down), true));
        assert_eq!(load.first, 1);
    }
    // Off-arrow services exhaust the delay without scrolling.
    let pause = usize::from(openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS);
    for _ in 0..pause {
        assert!(!sample(&mut load, &mut picker, None, true));
        assert_eq!(load.first, 1);
    }
    // Re-entering on pointer move does not step.
    assert!(!sample(&mut load, &mut picker, Some(down), false));
    assert_eq!(load.first, 1);
    // After count 10, every service tick steps by one until clamping at maximum.
    for expected in 2..=maximum {
        assert!(sample(&mut load, &mut picker, Some(down), true));
        assert_eq!(load.first, expected);
    }
    assert!(sample(&mut load, &mut picker, Some(down), true));
    assert_eq!(load.first, maximum);
    // Release cancels repeat and adds no extra step (picker_target is Some on release).
    assert!(target(&load, Some(down)).is_some());
    picker.cancel();
    assert_eq!(load.first, maximum);

    // Up arrow steps on press, skips 1..=10, repeats, and clamps at 0.
    assert!(sample(&mut load, &mut picker, Some(up), false));
    assert_eq!(load.first, maximum - 1);
    for _ in 1..=10 {
        assert!(!sample(&mut load, &mut picker, Some(up), true));
    }
    assert_eq!(load.first, maximum - 1);
    for expected in (0..maximum - 1).rev() {
        assert!(sample(&mut load, &mut picker, Some(up), true));
        assert_eq!(load.first, expected);
    }
    assert!(sample(&mut load, &mut picker, Some(up), true));
    assert_eq!(load.first, 0);
    picker.cancel();
    assert_eq!(load.first, 0);

    // Non-scrolling list keeps arrows inactive.
    load.entries.truncate(5);
    assert_eq!(load.scroll_maximum(0), 0);
    let short_up = 3 + load.entries.len();
    let short_down = short_up + 1;
    assert!(!load.scroll_arrow(short_up));
    assert!(!load.scroll_arrow(short_down));
    for arrow in [short_down, short_up] {
        assert!(!sample(&mut load, &mut picker, Some(arrow), false));
        for _ in 0..15 {
            assert!(!sample(&mut load, &mut picker, Some(arrow), true));
        }
        picker.cancel();
        assert_eq!(load.first, 0);
    }
}

#[test]
fn save_and_load_arrow_pointer_routes_have_identical_ui_tick_traces() {
    use crate::{
        menu::{PickerControl, PickerInput},
        save_dialog::scroll_test_support as save,
    };
    let root = Path::new("unused");
    let mut load = synthetic_load(root, root, root);
    load.visible = true;
    load.entries = (0..200)
        .map(|i| Entry {
            path: PathBuf::from(format!("{i}.sav")),
            name: format!("Invented slot {i}"),
            metadata: Err("invented metadata".into()),
            modified: None,
            writable_id: None,
        })
        .collect();
    let assets = save::synthetic_assets();
    let mut save = save::view(200);
    let mut picker = PickerInput::default();
    let arrow = ui::slider_arrows(LIST_SCROLL, true)[1];
    let point = [(arrow[0] + arrow[2]) / 2., (arrow[1] + arrow[3]) / 2.];
    // The Load route uses the real pointer/hit/activate entry points and the
    // same picker service as Menu; no direct row-index mutations.
    let load_sample = |load: &mut Load, picker: &mut PickerInput, service| {
        load.pointer(point);
        let target = load.hit(point).and_then(|i| {
            load.scroll_arrow_bar(i)
                .map(|bar| ((13, i), PickerControl::ScrollArrow(bar)))
        });
        if let Some((_, i)) = picker.sample_target(target, service, !service) {
            load.activate(i);
        }
    };
    save.mouse(&assets, Some(point), true);
    load_sample(&mut load, &mut picker, false);
    let mut save_trace = vec![save::first(&save)];
    let mut load_trace = vec![load.first];
    let mut expected_trace = vec![1];
    let pause = u32::from(openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS);
    // Vary redraws per UI tick, including catch-up ticks with no redraw.
    // The in-city Save service is called on redraws; Load receives event1.
    for tick in 1..=40 {
        load_sample(&mut load, &mut picker, true);
        let redraws = if tick % 3 == 0 { 0 } else { 3 };
        save.ui_tick = tick;
        for _ in 0..redraws {
            save.service_held(&assets, Some(point));
            save.service_held(&assets, Some(point));
        }
        if redraws != 0 {
            save_trace.push(save::first(&save));
            load_trace.push(load.first);
            expected_trace.push(1 + tick.saturating_sub(pause) as usize);
        }
    }
    assert_eq!(
        save_trace, load_trace,
        "Save and Load must use UI ticks, not redraws"
    );
    assert_eq!(
        load_trace, expected_trace,
        "press, pause, then one row per UI tick"
    );
    let stopped = load.first;
    save.mouse(&assets, Some(point), false);
    picker.cancel();
    for tick in 41..=50 {
        save.ui_tick = tick;
        save.service_held(&assets, Some(point));
        save.service_held(&assets, Some(point));
        assert_eq!(save::first(&save), stopped, "release stops Save");
        assert_eq!(load.first, stopped, "release stops Load");
    }
}

impl Load {
    pub(crate) fn held_arrow_test_fixture() -> Self {
        let root = Path::new("unused-invented-input");
        let mut load = synthetic_load(root, root, root);
        load.visible = true;
        load.bounds[21] = [338., 287., 588., 379.];
        load.description_tab = ui::synthetic_text_font(8, 11);
        let mut catalog = openmt2001::level_catalog::Catalog::default();
        catalog
            .register(
                openmt2001::level_catalog::Registration {
                    id: 77,
                    directory: b"invented".to_vec(),
                    labels: openmt2001::level_catalog::Labels::Literal {
                        title: b"Invented trial".to_vec(),
                        description: "Invented description for scrolling. "
                            .repeat(24)
                            .into_bytes(),
                    },
                    checksum: 0,
                },
                true,
                true,
            )
            .unwrap();
        load.level_text = LevelTextCatalog::new(&catalog, &[]);
        load.entries = (0..80)
            .map(|i| Entry {
                path: PathBuf::from(format!("invented-{i}.sav")),
                name: format!("Invented slot {i}"),
                metadata: Ok([77, 5, 9, 12]),
                modified: None,
                writable_id: None,
            })
            .collect();
        load
    }

    pub(crate) fn held_arrow_test_bounds() -> [[f32; 4]; 2] {
        [LIST_SCROLL, INFO_SCROLL]
    }

    pub(crate) fn held_arrow_test_positions(&self) -> [usize; 2] {
        [self.first, self.description_first]
    }
}

impl Load {
    pub(crate) fn scoped_import_test_fixture(root: &Path, imports: &Path) -> Self {
        let mut load = synthetic_load(root, root, imports);
        load.bounds[23] = [400., 400., 450., 430.];
        load.bounds[24] = [460., 400., 510., 430.];
        load.bounds[22] = [520., 400., 570., 430.];
        load
    }
    pub(crate) fn import_test_paths(&self) -> Vec<PathBuf> {
        self.entries
            .iter()
            .map(|entry| entry.path.clone())
            .collect()
    }
}
