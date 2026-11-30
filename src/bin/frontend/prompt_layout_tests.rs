use super::*;

fn screen_rect(rect: [f32; 4], size: [f32; 2]) -> [f32; 4] {
    [
        (rect[0] * PROJECTION[0] + PROJECTION[12] + 1.) * size[0] / 2.,
        (1. - rect[1] * PROJECTION[5] - PROJECTION[13]) * size[1] / 2.,
        (rect[2] * PROJECTION[0] + PROJECTION[12] + 1.) * size[0] / 2.,
        (1. - rect[3] * PROJECTION[5] - PROJECTION[13]) * size[1] / 2.,
    ]
}

fn near(actual: [f32; 4], expected: [f32; 4]) {
    for (a, e) in actual.into_iter().zip(expected) {
        assert!((a - e).abs() < 0.001, "{actual:?} != {expected:?}");
    }
}

#[test]
fn portrait_layout_width_anchor_and_wrap_use_shared_geometry() {
    // Synthetic mesh regions exercise the same rectangle derivation as loading.
    let regions = [
        [224., 139., 545., 282.],
        [225., 140., 544., 157.],
        [225., 158., 544., 282.],
        [234., 166., 304., 235.],
    ];
    let layout = PanelLayout::from_regions(&regions).unwrap();
    assert_eq!(layout.body, [304., 158., 544., 253.]);
    assert_eq!(layout.button, [354.5, 253., 414.5, 277.]);
    near(
        screen_rect(regions[0], [1024., 768.]),
        [358.4, 222.4, 872., 451.2],
    );
    near(screen_rect(regions[0], [640., 480.]), regions[0]);
    near(
        screen_rect(regions[0], [1280., 960.]),
        [448., 278., 1090., 564.],
    );

    let mut tab = vec![0; 4 + 224 * 44];
    tab[..4].copy_from_slice(&224u32.to_le_bytes());
    for glyph in tab[4..].as_chunks_mut::<44>().0 {
        glyph[32..36].copy_from_slice(&8i32.to_le_bytes());
        glyph[36..40].copy_from_slice(&12i32.to_le_bytes());
    }
    let text = vec![b'A' - 32; 33]; // 33 advances of 7 fit the 232-pixel wrap.
    let rows = text_rows(
        &tab,
        &test_language_map(),
        std::slice::from_ref(&text),
        layout.body,
        4,
    )
    .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0], text);
    let mut longer = vec![b'A' - 32; 32];
    longer.extend_from_slice(&[0, b'A' - 32]);
    assert_eq!(
        text_rows(&tab, &test_language_map(), &[longer], layout.body, 4).unwrap(),
        [vec![b'A' - 32; 32], vec![b'A' - 32]]
    );
    let quads = text_quads(
        &tab,
        &test_language_map(),
        &[text],
        layout.body,
        false,
        4,
        4,
        0,
        [0., -100.],
    )
    .unwrap();
    assert_eq!(quads.len(), 33);
    assert_eq!(quads[0].positions[0][0], 309.5);
    assert_eq!(quads[32].positions[0][0], 533.5);
    assert_eq!(quads[0].positions[0][1], 114.5);
    assert!(PanelLayout::from_regions(&regions[..3]).is_err());
}

#[test]
#[ignore = "requires supplied original prompt meshes, USA language and font metrics"]
fn original_portrait_layout_and_tutorial_one_three_lines() {
    let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
    let directory = read("ARCHIVE_DIR");
    let archive = read("ARCHIVE_BIN");
    let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let parameter = openmt2001::fixtures::path("PARAMETERS");
    let installer = parameter.parent().unwrap().parent().unwrap();
    let exe = openmt2001::fixtures::path("EXE");
    let language = exe
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("US/language/usa");
    let offsets = fs::read(language.join("tycoon.off")).unwrap();
    let bytes = fs::read(language.join("tycoon.bin")).unwrap();
    let mut at = 0;
    let strings = offsets
        .as_chunks::<2>()
        .0
        .iter()
        .map(|n| {
            let end = at + usize::from(u16::from_le_bytes(*n));
            let row = &bytes[at..end];
            at = end;
            row
        })
        .collect::<Vec<_>>();
    let executable = read("EXE");
    let image = openmt2001::pe::PeImage::parse(&executable).unwrap();
    let assets = Assets::load_portrait(&index, &archive, installer, &strings, &image).unwrap();
    near(
        screen_rect(assets.input_bounds, [1024., 768.]),
        [358.4072, 222.1193, 872.3531, 450.4156],
    );
    near(
        screen_rect(assets.title, [1024., 768.]),
        [359.68, 223.3993, 870.813, 250.2793],
    );
    near(assets.body, [304.15472, 157.22456, 544.2581, 251.83847]);
    near(
        [
            assets.portrait.vertices[0][0],
            assets.portrait.vertices[0][1],
            assets.portrait.vertices[2][0],
            assets.portrait.vertices[2][1],
        ],
        [233.75471, 165.2928, 304.15472, 234.8128],
    );
    let [x, y] = assets.arrow_origin();
    near([x, y, x, y], [384.52905, 218.96716, 384.52905, 218.96716]);
    let expected = [
        "Welcome to Monopoly Tycoon's tutorials. In this first one, you",
        "will be introduced to the buttons and panels you will need to",
        "play the game.",
    ];
    let text: Vec<_> = expected.join(" ").bytes().map(|b| b - 32).collect();
    let body_id = assets.strings.iter().position(|row| row == &text).unwrap();
    let rows = text_rows(
        &assets.tabs[0],
        &assets.strings[0],
        std::slice::from_ref(&assets.strings[body_id]),
        assets.body,
        4,
    )
    .unwrap();
    let decoded: Vec<_> = rows
        .iter()
        .map(|r| String::from_utf8(r.iter().map(|b| b + 32).collect()).unwrap())
        .collect();
    assert_eq!(decoded, expected);
    let quads = text_quads(
        &assets.tabs[0],
        &assets.strings[0],
        &[text],
        assets.body,
        false,
        4,
        0,
        BODY_LINE_GAP,
        [0.; 2],
    )
    .unwrap();
    // Compare the same glyph: different glyphs have different baselines/heights.
    let mut start = 0;
    let a_y: Vec<_> = rows
        .iter()
        .map(|row| {
            let a = start + row.iter().position(|&glyph| glyph == b'a' - 32).unwrap();
            start += row.len();
            quads[a].positions[0][1]
        })
        .collect();
    // font0 W height 8 plus 429b50's body line gap 2: rows 10 units apart,
    // 16 px at 1024x768 as in the original's Tutorial 1 capture.
    assert_eq!(a_y[1] - a_y[0], 10.);
    assert_eq!(a_y[2] - a_y[0], 20.);
    let mut state = State::default();
    state.submit(Request {
        script: None,
        dialog: None,
        title: 0,
        body: body_id as u32,
        dismissal_id: 1,
        card: None,
    });
    let surfaces = assets
        .message_surfaces(&state, false, [10., -100.], None)
        .unwrap();
    // Body pages are first, then title pages, through the production draw path.
    let body_page = &surfaces[assets.base.len() + 2];
    let actual = &body_page.vertices[0];
    assert_eq!(actual[0], quads[0].positions[0][0] + 10.);
    assert_eq!(actual[1], quads[0].positions[0][1] - 100.);
    assert_eq!(assets.button_at([10., -100.])[1], assets.button[1] - 100.);
    let frontend = Assets::load(&index, &archive, installer, &strings, &image).unwrap();
    assert!(frontend.input_bounds[2] < assets.input_bounds[2]);
    assert!(frontend.title[1] > assets.title[1]);
}

/// Synthetic prompt panel: authored-style regions, a uniform glyph table and
/// distinguishable portrait textures, enough to build every prompt surface.
fn synthetic_assets() -> Assets {
    let regions = [
        [224., 139., 545., 282.],
        [225., 140., 544., 157.],
        [225., 158., 544., 282.],
        [234., 166., 304., 235.],
    ];
    let layout = PanelLayout::from_regions(&regions).unwrap();
    let mut tab = vec![0; 4 + 224 * 44];
    tab[..4].copy_from_slice(&224u32.to_le_bytes());
    for glyph in tab[4..].as_chunks_mut::<44>().0 {
        glyph[32..36].copy_from_slice(&8i32.to_le_bytes());
        glyph[36..40].copy_from_slice(&12i32.to_le_bytes());
    }
    let texture = |side: u32| Surface {
        width: side,
        height: side,
        pixels: vec![255; (side * side * 4) as usize],
        ..Surface::solid()
    };
    let mut portrait = texture(3);
    textured_rect(&mut portrait, layout.portrait);
    let card_portraits = (0..10)
        .map(|_| {
            let mut surface = texture(5);
            textured_rect(&mut surface, layout.portrait);
            surface
        })
        .collect();
    let mut strings = vec![vec![b'A' - 32; 4]; 1800];
    strings[0] = test_language_map();
    strings[1763] = vec![b'Q' - 32; 9];
    strings[1764] = vec![b'D' - 32; 30];
    Assets {
        main: layout.main,
        input_bounds: regions[0],
        base: vec![texture(7)],
        portrait,
        card_portraits,
        buttons: vec![texture(2), texture(2), texture(2)],
        fonts: vec![vec![Surface::solid()], vec![Surface::solid()]],
        tabs: vec![tab.clone(), tab],
        strings,
        warning_strings: Default::default(),
        title: layout.title,
        body: layout.body,
        button: layout.button,
    }
}

#[test]
fn expired_prompt_snapshot_prepares_while_the_worker_holds_the_queue_lock() {
    let assets = synthetic_assets();
    let worker = SharedState::for_worker();
    worker.lock().submit(Request {
        script: None,
        dialog: Some(crate::human_dialog::Dialog {
            title: 1763,
            body: 1,
            portrait: crate::human_dialog::NO_PORTRAIT,
            timeout_ticks: Some(0),
            ..Default::default()
        }),
        title: 1763,
        body: 1,
        dismissal_id: 0,
        card: None,
    });
    let snapshot = worker.snapshot([5.; 2]).unwrap();
    let (locked, ready) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel();
    let shared = worker.clone();
    let thread = std::thread::spawn(move || {
        let mut state = shared.lock();
        assert!(state.timeout_event().is_some());
        state.finish_dismiss(vec![]);
        locked.send(()).unwrap();
        released.recv().unwrap();
    });
    ready.recv().unwrap();
    // The worker has expired the live head and still holds its queue lock.
    // This is the surface preparation used by prepare_snapshot, whose only
    // state argument is an owned Snapshot, never a MutexGuard or SharedState.
    let surfaces = assets.snapshot_surfaces(&snapshot, [0.; 2]);
    release.send(()).unwrap();
    thread.join().unwrap();
    assert!(!surfaces.unwrap().is_empty());
    // A later frame finds no head and skips preparation altogether.
    assert!(worker.snapshot([5.; 2]).is_none());
}

fn abandonment_state(portrait: u32) -> State {
    let dialog = crate::human_dialog::Dialog {
        portrait,
        ..crate::game_options::quit_dialog()
    };
    let mut state = State::default();
    state.submit(Request {
        script: None,
        dialog: Some(dialog),
        title: dialog.title,
        body: dialog.body,
        dismissal_id: 0,
        card: None,
    });
    state
}

fn portraits_drawn(surfaces: &[Surface]) -> Vec<u32> {
    surfaces
        .iter()
        .map(|s| s.width)
        .filter(|width| [3, 5].contains(width))
        .collect()
}

#[test]
fn synchronization_warning_ids_render_through_the_prompt_owner() {
    use openmt2001::network::synchronization::sample::{Field, Samples, WARNING_TITLE};
    let mut assets = synthetic_assets();
    for id in Field::ALL
        .into_iter()
        .map(Field::message_id)
        .chain([WARNING_TITLE])
    {
        // Authored glyphs keep this presentation check independent of originals.
        assets.warning_strings.insert(id, vec![b'W' - 32; 8]);
    }
    let local = openmt2001::network::synchronization::Sample {
        sender: 0,
        tick: 200,
        sums: [1; 5],
        round: 0,
        precision: 3,
        available: 0x1f,
    };
    let mut samples = Samples::default();
    samples.retain(local);
    samples.compare(openmt2001::network::synchronization::Sample {
        sender: 1,
        sums: [2; 5],
        round: 2,
        precision: 2,
        ..local
    });
    for field in Field::ALL {
        let request = samples.dialogs.next_request().unwrap();
        assert_eq!(request.body, field.message_id());
        let mut state = State::default();
        state.submit(request);
        let surfaces = assets
            .message_surfaces(&state, true, [0.; 2], None)
            .unwrap();
        assert!(portraits_drawn(&surfaces).is_empty());
        assert!(surfaces.iter().any(|s| !s.vertices.is_empty()));
        state.dialog_button(0);
        assert!(samples.dialogs.dismiss(state.take_dialog_replies()[0]));
    }
    assert!(samples.dialogs.next_request().is_none());
}

#[test]
fn late_command_warning_uses_the_blocking_prompt_owner_and_original_literal_id() {
    use openmt2001::network::{
        commands::LATE_MESSAGE,
        synchronization::sample::{Dialogs, WARNING_TITLE},
    };
    let mut assets = synthetic_assets();
    for id in [LATE_MESSAGE, WARNING_TITLE] {
        assets.warning_strings.insert(id, vec![b'W' - 32; 8]);
    }
    let mut dialogs = Dialogs::default();
    dialogs.push(LATE_MESSAGE);
    let mut state = State::default();
    state.submit(dialogs.next_request().unwrap());
    assert!(dialogs.is_waiting());
    assert!(dialogs.next_request().is_none());
    let surfaces = assets
        .message_surfaces(&state, true, [0.; 2], None)
        .unwrap();
    assert!(portraits_drawn(&surfaces).is_empty());
    assert!(surfaces.iter().any(|s| !s.vertices.is_empty()));
    state.dialog_button(0);
    assert!(dialogs.dismiss(state.take_dialog_replies()[0]));
    assert!(!dialogs.is_waiting());
}

#[test]
fn abandonment_prompt_and_unknown_portraits_draw_without_portrait() {
    let assets = synthetic_assets();
    assert_eq!(
        crate::game_options::quit_dialog().portrait,
        crate::human_dialog::NO_PORTRAIT
    );
    // In-city Quit: the portrait-free 88c0d4 owner, shifted once by (-40, 0),
    // with the two solid colored Yes/No backgrounds and no portrait.
    let mut state = abandonment_state(crate::human_dialog::NO_PORTRAIT);
    let buttons = assets.frontend_dialog_buttons(2);
    assert_eq!(buttons.len(), 2);
    for (shifted, bounds) in buttons.iter().zip(assets.dialog_buttons(2)) {
        assert_eq!(
            *shifted,
            [bounds[0] - 40., bounds[1], bounds[2] - 40., bounds[3]]
        );
    }
    state.cursor([buttons[1][0] + 1., buttons[1][1] + 1.]);
    state.dialog_mouse(true, &buttons);
    let surfaces = assets.frontend_prompt_surfaces(&state).unwrap();
    assert!(portraits_drawn(&surfaces).is_empty());
    let title = &surfaces[assets.base.len()];
    assert_eq!(title.vertices[0][0], assets.title[0] - 40.);
    let colored = &surfaces[assets.base.len() + 1..assets.base.len() + 3];
    assert!(
        colored
            .iter()
            .all(|s| s.width == 1 && !s.vertices.is_empty())
    );
    state.dialog_mouse(false, &buttons);
    assert_eq!(
        state.take_dialog_replies(),
        vec![crate::human_dialog::Reply {
            callback: openmt2001::human_dialog::quit::CITY_CALLBACK,
            context: 0,
            button: 1,
        }]
    );

    // The ordinary owner never fails on an absent or out-of-range portrait.
    for portrait in [crate::human_dialog::NO_PORTRAIT, 0, 262, 273, 9999] {
        let state = abandonment_state(portrait);
        let surfaces = assets
            .message_surfaces(&state, true, [0.; 2], None)
            .unwrap();
        assert!(portraits_drawn(&surfaces).is_empty(), "portrait {portrait}");
        assert!(assets.frontend_prompt_surfaces(&state).is_ok());
    }
    // Known portraits are still drawn in the portrait column.
    for (portrait, width) in [(302, 3), (263, 5), (272, 5)] {
        let surfaces = assets
            .message_surfaces(&abandonment_state(portrait), true, [0.; 2], None)
            .unwrap();
        assert_eq!(portraits_drawn(&surfaces), [width], "portrait {portrait}");
    }
}

#[test]
fn save_and_load_confirmations_use_the_portrait_free_owner() {
    // Overwrite (497f60), Delete Saved Game (4981d0) and Load's Delete
    // (495191) raise the 88c0d4 owner as Quit does: no portrait, the panel
    // shifted by (-40, 0) and solid colored Yes/No buttons.
    let assets = synthetic_assets();
    let buttons = assets.frontend_dialog_buttons(2);
    for (title, body) in [(0x661, 0x65f), (0x65e, 0x660)] {
        // Not even the default portrait word draws Mr. Monopoly here.
        for portrait in [crate::human_dialog::NO_PORTRAIT, 302] {
            let dialog = crate::human_dialog::Dialog {
                portrait,
                title,
                body,
                buttons: [0x664, 0x665],
                button_count: 2,
                timeout: false,
                ..crate::human_dialog::Dialog::default()
            };
            let [l, t, r, b] = buttons[0];
            let surfaces = assets
                .screen_confirmation_surfaces(dialog, [(l + r) * 0.5, (t + b) * 0.5], Some(0))
                .unwrap();
            assert!(portraits_drawn(&surfaces).is_empty(), "portrait {portrait}");
            let title_bar = &surfaces[assets.base.len()];
            assert_eq!(title_bar.vertices[0][0], assets.title[0] - 40.);
            let colored = &surfaces[assets.base.len() + 1..assets.base.len() + 3];
            for (button, bounds) in colored.iter().zip(&buttons) {
                assert_eq!(button.width, 1, "solid button background");
                let xs = button.vertices.iter().map(|v| v[0]);
                let ys = button.vertices.iter().map(|v| v[1]);
                let drawn = [
                    xs.clone().fold(f32::MAX, f32::min),
                    ys.clone().fold(f32::MAX, f32::min),
                    xs.fold(f32::MIN, f32::max),
                    ys.fold(f32::MIN, f32::max),
                ];
                for (d, e) in drawn.into_iter().zip(*bounds) {
                    assert!((d - e).abs() <= 1., "{drawn:?} != {bounds:?}");
                }
            }
        }
    }
}

#[test]
fn portrait_free_title_and_message_rows_centre_without_a_vertical_margin() {
    // The 88c0d4 owner's text objects keep their constructed vertical offset
    // of 0 (440160 -> 440540; setup's configure(4,4,-999) leaves it), so
    // 4406a0 centres the title and message rows with no 4-unit drop. At
    // 1024x768 that drop was the 6 px of #595.
    let assets = synthetic_assets();
    let dialog = crate::human_dialog::Dialog {
        portrait: crate::human_dialog::NO_PORTRAIT,
        title: 0x661,
        body: 0x65f,
        buttons: [0x664, 0x665],
        button_count: 2,
        timeout: false,
        ..crate::human_dialog::Dialog::default()
    };
    let surfaces = assets
        .screen_confirmation_surfaces(dialog, [-1.; 2], None)
        .unwrap();
    // Base, title bar and two button backgrounds; then the body page, the
    // title page and the button labels (429e30 draws the body first).
    let body_page = &surfaces[assets.base.len() + 3];
    let title_page = &surfaces[assets.base.len() + 4];
    let offset = crate::desktop_quit::OFFSET;
    let tab = &assets.tabs[0];
    let main = assets.main;
    let body_bounds = [
        main[0],
        main[1],
        main[2],
        ((3. * f64::from(main[3]) + f64::from(main[1])) * 0.25 + 2.) as f32,
    ];
    let row = std::slice::from_ref(&assets.strings[0x65f]);
    let centred = text_quads(
        tab,
        &test_language_map(),
        row,
        body_bounds,
        true,
        4,
        0,
        BODY_LINE_GAP,
        offset,
    )
    .unwrap();
    let dropped = text_quads(
        tab,
        &test_language_map(),
        row,
        body_bounds,
        true,
        4,
        4,
        BODY_LINE_GAP,
        offset,
    )
    .unwrap();
    assert_eq!(body_page.vertices[0][1], centred[0].positions[0][1]);
    assert_eq!(dropped[0].positions[0][1] - centred[0].positions[0][1], 4.);
    let row = std::slice::from_ref(&assets.strings[0x661]);
    let centred = text_quads(
        &assets.tabs[1],
        &assets.strings[0],
        row,
        assets.title,
        true,
        4,
        0,
        0,
        offset,
    )
    .unwrap();
    assert_eq!(title_page.vertices[0][1], centred[0].positions[0][1]);
}

#[test]
fn portrait_prompt_title_and_message_rows_have_no_vertical_margin() {
    // The Mr. Monopoly prompt's text objects keep the constructed vertical
    // offset of 0 too: 428fd0 configures them with (4,4,-999) and 429af0
    // reconfigures the body with (3,4,-999), neither touching +0x19c. 4406a0
    // then places each block at trunc(top) + trunc((height - rows) * 0.5).
    let assets = synthetic_assets();
    let mut state = State::default();
    state.submit(Request {
        script: None,
        dialog: None,
        title: 1763,
        body: 1764,
        dismissal_id: 1,
        card: None,
    });
    let surfaces = assets
        .message_surfaces(&state, true, [0.; 2], None)
        .unwrap();
    assert_eq!(portraits_drawn(&surfaces), [3]);
    // Base, title bar, portrait and the Continue background; then the body
    // page and the title page (429e30 draws the body first).
    let body_page = &surfaces[assets.base.len() + 3];
    let title_page = &surfaces[assets.base.len() + 4];
    // Body [304, 158, 544, 253], one 12-unit row: 158 + trunc(83 * 0.5) = 199;
    // the glyph's first corner sits 11.5 below the row top.
    assert_eq!(body_page.vertices[0][1], 199. + 11.5);
    // Title [225, 140, 544, 157]: 140 + trunc(5 * 0.5) = 142.
    assert_eq!(title_page.vertices[0][1], 142. + 11.5);
    // The 4-unit drop the engine used to add would move both blocks down.
    let row = std::slice::from_ref(&assets.strings[1764]);
    let dropped = text_quads(
        &assets.tabs[0],
        &assets.strings[0],
        row,
        assets.body,
        false,
        4,
        4,
        BODY_LINE_GAP,
        [0.; 2],
    )
    .unwrap();
    assert_eq!(dropped[0].positions[0][1] - body_page.vertices[0][1], 4.);
}

/// Three 30-glyph words separated by spaces: three rows in either body width.
fn three_row_body() -> Vec<u8> {
    let word = vec![b'D' - 32; 30];
    [word.as_slice(), &[0], &word, &[0], &word].concat()
}

/// First-corner y of each row's first glyph on a body page (six vertices a
/// glyph, thirty glyphs a row).
fn row_tops(page: &Surface) -> Vec<f32> {
    (0..3).map(|row| page.vertices[row * 30 * 6][1]).collect()
}

#[test]
fn portrait_prompt_body_rows_are_w_height_plus_the_line_gap_apart() {
    // 4406a0: pitch = W height (12 here) + the +0x144 gap that 429b50 sets
    // to 2 on the body; the three-row block centres as 3*12 + 2*2 = 40.
    let mut assets = synthetic_assets();
    assets.strings[1764] = three_row_body();
    let mut state = State::default();
    state.submit(Request {
        script: None,
        dialog: None,
        title: 1763,
        body: 1764,
        dismissal_id: 1,
        card: None,
    });
    let surfaces = assets
        .message_surfaces(&state, true, [0.; 2], None)
        .unwrap();
    let body_page = &surfaces[assets.base.len() + 3];
    // Body [304, 158, 544, 253]: 158 + trunc((95 - 40) * 0.5) = 185.
    assert_eq!(row_tops(body_page), [185. + 11.5, 199. + 11.5, 213. + 11.5]);
}

#[test]
fn portrait_free_prompt_body_rows_are_w_height_plus_the_line_gap_apart() {
    // The Quit-style 88c0d4 owner activates through the same 429b50, so its
    // full-width body carries the same gap of 2.
    let mut assets = synthetic_assets();
    assets.strings[1764] = three_row_body();
    let mut state = State::default();
    state.submit(Request {
        script: None,
        dialog: None,
        title: 1763,
        body: 1764,
        dismissal_id: 1,
        card: None,
    });
    let surfaces = assets.frontend_prompt_surfaces(&state).unwrap();
    let body_page = surfaces
        .iter()
        .find(|page| page.vertices.len() == 90 * 6)
        .expect("three-row body page");
    // Body [225, 158, 544, 253] (bottom from 428fd0), centred the same way,
    // then moved by the owner's (-40, 0) position.
    let y = crate::desktop_quit::OFFSET[1];
    assert_eq!(
        row_tops(body_page),
        [185. + 11.5 + y, 199. + 11.5 + y, 213. + 11.5 + y]
    );
}

#[test]
fn prompt_title_and_button_labels_keep_no_line_gap() {
    // 428fd0's gap store (429229) lands past the slot's two text fields, so
    // only the body has a gap: a two-row title stays one W height per row.
    let mut tab = vec![0; 4 + 224 * 44];
    tab[..4].copy_from_slice(&224u32.to_le_bytes());
    for glyph in tab[4..].as_chunks_mut::<44>().0 {
        glyph[32..36].copy_from_slice(&8i32.to_le_bytes());
        glyph[36..40].copy_from_slice(&12i32.to_le_bytes());
    }
    let word = vec![b'D' - 32; 30];
    let text = [word.as_slice(), &[0], &word].concat();
    let bounds = [304., 158., 544., 253.];
    let tops = |gap| {
        let quads = text_quads(
            &tab,
            &test_language_map(),
            std::slice::from_ref(&text),
            bounds,
            false,
            4,
            0,
            gap,
            [0.; 2],
        )
        .unwrap();
        [quads[0].positions[0][1], quads[30].positions[0][1]]
    };
    // Untouched gap: 158 + trunc((95 - 24) * 0.5) = 193, rows 12 apart.
    assert_eq!(tops(0), [193. + 11.5, 205. + 11.5]);
    // Body gap: 158 + trunc((95 - 26) * 0.5) = 192, rows 14 apart.
    assert_eq!(tops(BODY_LINE_GAP), [192. + 11.5, 206. + 11.5]);
}
