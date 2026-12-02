//! CI coverage of the surfaces and input used by the live business panel.
use super::*;
use openmt2001::business_report::{Graph, Report};

fn ascii(text: &str) -> Vec<u8> {
    text.bytes().map(|b| b - 32).collect()
}
fn tagged(tag: u8) -> Surface {
    let mut surface = Surface::solid();
    surface.pixels[0] = tag;
    surface
}
fn assets() -> Assets {
    let mut strings = vec![vec![]; 2245];
    // Row 0: printable ASCII onto its own glyphs, as the US row maps it.
    strings[0] = (0..95).collect();
    for (id, text) in [
        (9, "%s: %s"),
        (
            82,
            "If the sty is not yours, the wizard will never topple it.",
        ),
        (84, "Price to Flatten:"),
        (85, "REPAINTIT"),
        (87, "Price for repaint:"),
        (88, "FLATTEN!"),
        (93, "Lantern Tenure"),
        (128, "Kiosks"),
        (129, "Lamp Depot"),
        (130, "Ribbon Stalls"),
        (1118, "Lantern Weight"),
        (1413, "Parting Worth"),
        (1414, "Own The Sign"),
        (1415, "ACQUIRE"),
        (1416, "VEND"),
        (2243, "$"),
    ] {
        strings[id] = ascii(text);
    }
    // USA currency layout: the symbol leads the amount.
    strings[2244] = vec![b'L'];
    let mut tab = ui::synthetic_text_font(4, 8);
    // Encode each glyph in its U coordinate so tests can read the actual
    // submitted bold-font batch without invoking a GPU or duplicating layout.
    for glyph in 0..96 {
        for corner in 0..4 {
            let at = 4 + glyph * 44 + corner * 8;
            tab[at..at + 4].copy_from_slice(&(glyph as f32).to_le_bytes());
        }
    }
    let bounds = [32., 20., 196., 300.];
    Assets {
        base: vec![],
        title_backgrounds: vec![tagged(200)],
        textures: (0..300).map(|i| tagged(i as u8)).collect(),
        action_buttons: std::array::from_fn(|_| [76, 77, 78, 143].map(tagged)),
        detail_arrows: std::array::from_fn(|_| {
            openmt2001::gameplay_values::panels::BUSINESS_DETAIL_ARROW_IMAGES
                .map(|i| tagged(i as u8))
        }),
        display: [640, 480],
        fonts: [
            vec![tagged(240); 2],
            vec![tagged(241); 2],
            vec![tagged(242); 2],
        ],
        tabs: [tab.clone(), tab.clone(), tab.clone()],
        title_fonts: vec![tagged(243); 2],
        title_tab: tab,
        strings,
        modes: std::array::from_fn(|i| [0., i as f32 * 24., 16., i as f32 * 24. + 16.]),
        bounds,
        title_text_bounds: [32., 0., 196., 18.],
        layout: Layout::new(bounds, [64, 16]),
        detail_buttons: [[0.; 4]; 2],
        information: ui::mpp_modes(bounds, [16, 16]).unwrap(),
        color: 0xffffffff,
        palette: vec![0xff6ed1e1; 19],
        report_line_height: 10,
    }
}
fn inspection() -> Inspection {
    let mut owner_name = [0; 96];
    owner_name[..3].copy_from_slice(b"ref");
    Inspection {
        building: 0,
        business_label: 128,
        demolition_label: 128,
        owned: true,
        owner_name,
        owner_character: None,
        report: Report {
            summary: vec![],
            income: vec![],
            expenses: vec![],
            highlight: [0; 3],
        },
        graph: Graph {
            points: [[0.; 2]; 4],
            rect: [0.; 4],
            plot: [0.; 4],
            domain: [0., 0., 1., 1.],
        },
        base_value: 1029.23,
        rent_age: 41,
        trade_price: Some(411.692),
        demolition_price: Some(252.),
        permissions: openmt2001::business_permissions::Permissions {
            modes: [true; 6],
            reset_management_mode: false,
            trade: Some(openmt2001::business_permissions::Trade::Sell),
            convert: true,
            demolish: true,
        },
        conversions: vec![
            crate::business_operations::Conversion {
                kind: 2,
                label: 129,
                price: 920.,
            },
            crate::business_operations::Conversion {
                kind: 3,
                label: 130,
                price: 1082.,
            },
        ],
    }
}
fn bold(surfaces: &[Surface]) -> &Surface {
    surfaces
        .iter()
        .find(|s| s.pixels[0] == 240 && !s.vertices.is_empty())
        .unwrap()
}
fn text(surface: &Surface) -> String {
    surface
        .vertices
        .as_chunks::<6>()
        .0
        .iter()
        .map(|q| (q[0][6] as u8 + 32) as char)
        .collect()
}
fn click(view: &mut View, assets: &Assets, rect: [f32; 4]) {
    let p = Some([(rect[0] + rect[2]) / 2., (rect[1] + rect[3]) / 2.]);
    view.mouse(assets, p, true);
    view.held_update(assets);
    view.mouse(assets, p, false);
}

#[test]
fn detail_selector_draws_translucent_navy_before_arrows_and_caption_only_in_summary() {
    use openmt2001::business_report::{Row, Value};
    for offset in [[0., 0.], [100., 50.]] {
        let mut assets = assets();
        assets.bounds = [32. + offset[0], 20. + offset[1], 190. + offset[0], 300.];
        assets.detail_arrows[0][0].height = 16;
        assets.detail_buttons = [
            [
                56. + offset[0],
                160. + offset[1],
                72. + offset[0],
                176. + offset[1],
            ],
            [
                150. + offset[0],
                160. + offset[1],
                166. + offset[0],
                176. + offset[1],
            ],
        ];
        for id in 1502..=1504 {
            assets.strings[id] = ascii("Detail");
        }
        let mut data = inspection();
        data.graph.rect = [34., 180., 150., 102.];
        data.graph.plot = [50., 190., 125., 75.];
        data.graph.domain = [0., 0., 10., 100.];
        // Both retail and apartment reports have expense rows. Class 2
        // returns an empty expense list (0x407010), hiding the selector.
        data.report.expenses.push(Row {
            label: 0,
            value: Value::Empty,
        });
        let mut view = View {
            inspection: Some(data),
            ..Default::default()
        };
        let band_index = |surfaces: &[Surface]| {
            surfaces.iter().position(|s| {
                s.alpha == [0xcc; 6]
                    && s.vertices
                        .iter()
                        .all(|v| v[3..6] == [24. / 255., 48. / 255., 136. / 255.])
            })
        };
        for detail in 0..3 {
            view.detail = detail;
            let surfaces = assets.surfaces(&view, 128).unwrap();
            let index = band_index(&surfaces).expect("ordinary summary selector band");
            let band = &surfaces[index];
            assert_eq!(band.vertices[0][..2], [58. + offset[0], 162. + offset[1]]);
            assert_eq!(band.vertices[2][..2], [155. + offset[0], 174. + offset[1]]);
            for (i, texture) in [97, 101].into_iter().enumerate() {
                assert_eq!(surfaces[index + i + 1].pixels[0], texture);
            }
            assert!(
                surfaces
                    .iter()
                    .position(|s| std::ptr::eq(s, bold(&surfaces)))
                    .unwrap()
                    > index
            );
            assert!(text(bold(&surfaces)).contains("Detail"));
        }
        for (mode, info) in [(0, 1), (1, 0), (2, 0), (3, 0), (4, 0)] {
            view.mode = mode;
            view.info = info;
            assert_eq!(band_index(&assets.surfaces(&view, 128).unwrap()), None);
        }
        view.mode = 0;
        view.info = 0;
        view.inspection.as_mut().unwrap().report.expenses.clear();
        assert_eq!(band_index(&assets.surfaces(&view, 128).unwrap()), None);
        view.inspection = None;
        assert_eq!(band_index(&assets.surfaces(&view, 128).unwrap()), None);
    }
}

fn permissions(owner: u32) -> openmt2001::business_permissions::Permissions {
    openmt2001::business_permissions::evaluate(&openmt2001::business_permissions::Inputs {
        building_present: true,
        business_class: Some(0),
        business_kind: 0,
        business_owner: owner,
        category_owner: 0,
        current_player: 1,
        category_reserved: 0,
        pending: [0; 3],
    })
}

fn assert_action_tabs(assets: &Assets, view: &mut View, visible: &[usize]) {
    let surfaces = assets.surfaces(view, 128).unwrap();
    for (mode, texture) in [66, 25, 67, 74, 23].into_iter().enumerate() {
        let mut icon = assets.textures[texture].clone();
        quad(&mut icon, assets.modes[mode], 0xffffffff);
        let same_rectangle = |s: &Surface| {
            s.vertices.len() == icon.vertices.len()
                && s.vertices
                    .iter()
                    .zip(&icon.vertices)
                    .all(|(a, b)| a[..2] == b[..2])
        };
        assert_eq!(
            surfaces
                .iter()
                .any(|s| s.pixels == icon.pixels && same_rectangle(s)),
            visible.contains(&mode),
            "mode {mode} icon must appear only when admitted, at its fixed rectangle"
        );
        let backing_count = surfaces
            .iter()
            .filter(|s| {
                openmt2001::gameplay_values::panels::SIDE_BUTTON_IMAGES
                    .contains(&(s.pixels[0] as usize))
                    && same_rectangle(s)
            })
            .count();
        assert_eq!(backing_count, usize::from(visible.contains(&mode)));

        let [l, t, r, b] = assets.modes[mode];
        let point = Some([(l + r) / 2., (t + b) / 2.]);
        if visible.contains(&mode) {
            assert_eq!(
                view.tutorial_control_at(assets, point),
                Some(9 + mode as u32)
            );
        } else {
            let before = (
                view.mode,
                view.navigation,
                view.action,
                view.selected,
                view.refresh,
            );
            assert_eq!(view.tutorial_control_at(assets, point), None);
            assert_eq!(view.hovered, None);
            click(view, assets, assets.modes[mode]);
            assert_eq!(
                (
                    view.mode,
                    view.navigation,
                    view.action,
                    view.selected,
                    view.refresh
                ),
                before
            );
            assert_eq!(view.take_tutorial_control(), None);
            assert!(!view.captured());
        }
    }
}

#[test]
fn ownership_controls_visible_action_tabs_and_hidden_tabs_ignore_input() {
    let assets = assets();
    for (owner, visible) in [
        (1, &[0, 1, 2, 3, 4][..]),
        (0, &[0, 1][..]),
        (2, &[0, 1][..]),
    ] {
        let mut data = inspection();
        data.owned = owner == 1;
        data.permissions = permissions(owner);
        let mut view = View {
            inspection: Some(data),
            ..Default::default()
        };
        assert_action_tabs(&assets, &mut view, visible);
    }
}

#[test]
fn selling_while_panel_is_open_refreshes_tabs_and_cancels_a_hidden_tab_click() {
    let assets = assets();
    let mut view = View {
        building: Some(0),
        mode: 2,
        inspection: Some(inspection()),
        ..Default::default()
    };
    click(&mut view, &assets, assets.layout.action);
    assert_eq!(
        view.action.take(),
        Some(openmt2001::business_controls::Action::Trade)
    );
    let (action_tx, action_rx) = mpsc::channel();
    view.action_pending = Some(action_rx);
    action_tx.send(Ok(true)).unwrap();
    view.poll();
    assert!(view.refresh);

    // A tab pressed before the ownership update must not activate on release.
    let [l, t, r, b] = assets.modes[3];
    let point = Some([(l + r) / 2., (t + b) / 2.]);
    view.mouse(&assets, point, true);
    assert!(view.captured());
    let mut sold = inspection();
    sold.owned = false;
    sold.owner_character = None;
    sold.permissions = permissions(0);
    let (tx, rx) = mpsc::channel();
    view.pending = Some(rx);
    tx.send(Ok(sold)).unwrap();
    view.poll();
    // 0x407f60 refreshes the retained trade report after an ownership change;
    // losing tab/action admission does not select the summary report.
    // This inspection reply is separate from the explicit 0x407660 trade-
    // completion callback, whose selector reset is tested independently.
    assert_eq!(view.mode, 2);
    let [l, t, r, b] = assets.layout.action;
    assert_eq!(
        view.click_target(&assets, Some([(l + r) / 2., (t + b) / 2.])),
        None
    );
    view.mouse(&assets, point, false);
    assert_eq!(view.mode, 2);
    assert_eq!(view.action, None);
    assert_eq!(view.take_tutorial_control(), None);
    assert_action_tabs(&assets, &mut view, &[0, 1]);
}
#[test]
fn sell_draws_three_bold_rows_with_live_values_and_submits_trade() {
    let assets = assets();
    let mut view = View {
        mode: 2,
        inspection: Some(inspection()),
        ..Default::default()
    };
    let surfaces = assets.surfaces(&view, 128).unwrap();
    let font = bold(&surfaces);
    assert_eq!(
        text(font),
        "Lantern Weight$1029.23Lantern Tenure41Parting Worth$411.69"
    );
    let quads = font.vertices.as_chunks::<6>().0;
    for (offset, y) in [(0, 23.), (22, 33.), (38, 43.)] {
        let top = quads[offset]
            .iter()
            .map(|v| v[1])
            .fold(f32::INFINITY, f32::min);
        assert_eq!(top, y - 0.5);
    }
    assert!(
        surfaces
            .iter()
            .any(|s| s.pixels[0] == 76 && !s.vertices.is_empty())
    );
    click(&mut view, &assets, assets.layout.action);
    assert_eq!(
        view.action,
        Some(openmt2001::business_controls::Action::Trade)
    );
}

fn button(surfaces: &[Surface]) -> &Surface {
    surfaces
        .iter()
        .find(|s| s.pixels[0] == 241 && !s.vertices.is_empty())
        .unwrap()
}
/// A landlord's takeover page (video jF7L4owegzM 16:00): 407f60 fills the
/// same three rows as the owner's sale page, the last with row 1414, then
/// the 1415 button, and never writes the description sentence.
#[test]
fn takeover_draws_three_rows_with_buy_out_cost_and_no_sentence_then_submits_trade() {
    let assets = assets();
    let mut data = inspection();
    data.owned = false;
    data.base_value = 447.11;
    data.rent_age = 0;
    data.trade_price = Some(268.266);
    data.permissions.modes = [true, true, true, false, false, true];
    data.permissions.trade = Some(openmt2001::business_permissions::Trade::Takeover);
    data.permissions.convert = false;
    data.permissions.demolish = false;
    let mut view = View {
        mode: 2,
        inspection: Some(data),
        ..Default::default()
    };
    let surfaces = assets.surfaces(&view, 128).unwrap();
    let font = bold(&surfaces);
    assert_eq!(
        text(font),
        "Lantern Weight$447.11Lantern Tenure0Own The Sign$268.27"
    );
    let quads = font.vertices.as_chunks::<6>().0;
    for (offset, y) in [(0, 23.), (21, 33.), (36, 43.)] {
        let top = quads[offset]
            .iter()
            .map(|v| v[1])
            .fold(f32::INFINITY, f32::min);
        assert_eq!(top, y - 0.5);
    }
    assert_eq!(text(button(&surfaces)), "ACQUIRE");
    assert!(
        surfaces
            .iter()
            .any(|s| s.pixels[0] == 76 && !s.vertices.is_empty())
    );
    click(&mut view, &assets, assets.layout.action);
    assert_eq!(
        view.action,
        Some(openmt2001::business_controls::Action::Trade)
    );
}
/// 4085e0 writes 82 only on the Demolish page, when the business owner is not
/// the current player, and still writes the demolition quote. The tab is
/// owner-only, so this exercises the gate alone.
#[test]
fn demolish_page_shows_not_owner_sentence_instead_of_owner_caption() {
    let assets = assets();
    let mut data = inspection();
    data.owned = false;
    let view = View {
        mode: 4,
        inspection: Some(data),
        ..Default::default()
    };
    let surfaces = assets.surfaces(&view, 128).unwrap();
    // The sentence wraps inside the description box; the break eats a space.
    assert_eq!(
        text(bold(&surfaces)).replace(' ', ""),
        "If the sty is not yours, the wizard will never topple it.Price to Flatten:$252.00"
            .replace(' ', "")
    );
}
#[test]
fn refurbish_draws_centered_white_header_and_each_price() {
    let assets = assets();
    let mut view = View {
        mode: 3,
        inspection: Some(inspection()),
        ..Default::default()
    };
    let surfaces = assets.surfaces(&view, 128).unwrap();
    let font = bold(&surfaces);
    assert_eq!(
        text(font),
        "ref: KiosksLamp Depot$920.00Ribbon Stalls$1082.00"
    );
    let header = &font.vertices[..11 * 6];
    assert!(header.iter().all(|v| v[3..6] == [1., 1., 1.]));
    let left = header.iter().map(|v| v[0]).fold(f32::INFINITY, f32::min);
    let right = header
        .iter()
        .map(|v| v[0])
        .fold(f32::NEG_INFINITY, f32::max);
    // Native centering uses width-minus-one advances and integer rounding.
    assert_eq!((left + right) / 2., 114.5);
    // Inset 3 and the final glyph's width-minus-one advance leave the
    // full glyph edge two units inside the list, before the half-pixel shift.
    for index in [27, 48] {
        let q = &font.vertices[index * 6..(index + 1) * 6];
        assert_eq!(
            q.iter().map(|v| v[0]).fold(f32::NEG_INFINITY, f32::max),
            177.5
        );
    }
    assert!(
        surfaces
            .iter()
            .any(|s| s.pixels[0] == 143 && !s.vertices.is_empty())
    );
    for arrow in [108, 96] {
        assert!(
            surfaces
                .iter()
                .any(|s| s.pixels[0] == arrow && !s.vertices.is_empty())
        );
    }
    let list = assets.conversion_list().unwrap();
    click(&mut view, &assets, list.highlight(1));
    assert_eq!(view.selected, Some(1));
    let surfaces = assets.surfaces(&view, 128).unwrap();
    let mut highlight = Surface::solid();
    highlight.rect(
        list.highlight(1),
        [openmt2001::frontend_list::SELECTED_COLOR; 4],
    );
    assert!(surfaces.iter().any(|s| s.vertices == highlight.vertices));
    click(&mut view, &assets, assets.layout.action);
    assert_eq!(
        view.action,
        Some(openmt2001::business_controls::Action::Convert {
            selected_label: 130
        })
    );
}
#[test]
fn refurbish_quote_tracks_selection_and_hides_after_reset() {
    let assets = assets();
    let mut view = View {
        mode: 3,
        inspection: Some(inspection()),
        ..Default::default()
    };
    let list = assets.conversion_list().unwrap();
    let rows = "Lamp Depot$920.00Ribbon Stalls$1082.00";
    let assert_quote = |view: &View, quote: &str| {
        let surfaces = assets.surfaces(view, 128).unwrap();
        assert_eq!(text(bold(&surfaces)), format!("ref: Kiosks{quote}{rows}"));
        if !quote.is_empty() {
            let mut expected = assets.fonts[0].clone();
            ui::text_fit(
                &mut expected,
                &assets.tabs[0],
                &assets.strings[87],
                assets.layout.quote,
                false,
                assets.color,
            )
            .unwrap();
            let caption = &bold(&surfaces).vertices[11 * 6..(11 + 18) * 6];
            assert_eq!(caption, expected[0].vertices);
        }
    };
    assert_quote(&view, "");
    click(&mut view, &assets, list.highlight(0));
    assert_quote(&view, "Price for repaint:$920.00");
    assert_eq!(view.take_tutorial_producer(), Some((40, 7)));
    click(&mut view, &assets, list.highlight(1));
    assert_quote(&view, "Price for repaint:$1082.00");
    assert_eq!(view.take_tutorial_producer(), Some((40, 7)));

    click(&mut view, &assets, assets.modes[2]);
    assert_eq!(view.selected, None);
    assert!(!text(bold(&assets.surfaces(&view, 128).unwrap())).contains("Price for repaint"));
    click(&mut view, &assets, assets.modes[3]);
    assert_quote(&view, "");

    click(&mut view, &assets, list.highlight(0));
    let (tx, rx) = std::sync::mpsc::channel();
    view.action_pending = Some(rx);
    tx.send(Ok(false)).unwrap();
    view.poll();
    assert_eq!(view.selected, Some(0));
    assert_quote(&view, "Price for repaint:$920.00");
    assert!(view.enabled_cursor_hover(
        &assets,
        Some([
            (assets.layout.action[0] + assets.layout.action[2]) * 0.5,
            (assets.layout.action[1] + assets.layout.action[3]) * 0.5,
        ])
    ));
    let (tx, rx) = std::sync::mpsc::channel();
    view.action_pending = Some(rx);
    tx.send(Ok(true)).unwrap();
    view.poll();
    assert_eq!(view.selected, None);
    assert_quote(&view, "");
}
#[test]
fn refurbish_scrollbar_changes_visible_rows_and_hit_selection() {
    let assets = assets();
    let mut data = inspection();
    data.conversions = (0..40)
        .map(|i| crate::business_operations::Conversion {
            kind: i,
            label: 129,
            price: 100. + i as f32,
        })
        .collect();
    let mut view = View {
        mode: 3,
        inspection: Some(data),
        ..Default::default()
    };
    let arrows = ui::slider_arrows(assets.conversion_scrollbar(), true);
    click(&mut view, &assets, arrows[1]);
    assert_eq!(view.scroll, 1);
    assert_eq!(view.selected, None);
    let list = assets.conversion_list().unwrap();
    click(&mut view, &assets, list.highlight(0));
    assert_eq!(view.selected, Some(1));
    let surfaces = assets.surfaces(&view, 128).unwrap();
    assert!(
        text(bold(&surfaces)).starts_with("ref: KiosksPrice for repaint:$101.00Lamp Depot$101.00")
    );
    let track = ui::slider_track(assets.conversion_scrollbar(), true);
    view.mouse(&assets, Some([188., track[1]]), true);
    view.pointer(&assets, Some([188., track[3] + 30.]));
    view.held_update(&assets);
    view.mouse(&assets, Some([188., track[3] + 30.]), false);
    assert_eq!(view.scroll, 41 - list.visible_rows());
    click(&mut view, &assets, list.highlight(list.visible_rows() - 2));
    assert_eq!(view.selected, Some(39));
    click(&mut view, &assets, list.highlight(list.visible_rows() - 1));
    assert_eq!(
        view.selected,
        Some(39),
        "blank bottom slot is not selectable"
    );
    click(&mut view, &assets, arrows[1]);
    assert_eq!(view.scroll, 41 - list.visible_rows());
    assert_eq!(view.selected, Some(39));
}
#[test]
fn refurbish_hover_pulses_on_ui_ticks_and_keeps_selected_band() {
    let assets = assets();
    let list = assets.conversion_list().unwrap();
    let mut view = View {
        mode: 3,
        inspection: Some(inspection()),
        ..Default::default()
    };
    let rect = list.highlight(1);
    let point = Some([(rect[0] + rect[2]) * 0.5, (rect[1] + rect[3]) * 0.5]);
    view.pointer(&assets, point);
    for (tick, color) in [(0, 0xf76ed1e1), (15, 0x7f6ed1e1), (31, 0xff6ed1e1)] {
        // The world/report clock stays frozen, as it does while paused.
        view.ui_tick = tick;
        let mut expected = Surface::solid();
        expected.rect(rect, [color; 4]);
        let surfaces = assets.surfaces(&view, 128).unwrap();
        assert!(surfaces.iter().any(|s| s.vertices == expected.vertices));
        assert_eq!(view.selected, None);
        assert_eq!(view.logic_tick, 0);
    }
    click(&mut view, &assets, list.highlight(0));
    view.pointer(&assets, point);
    let surfaces = assets.surfaces(&view, 128).unwrap();
    for (row, color) in [(0, 0xff288be1), (1, 0xff6ed1e1)] {
        let mut expected = Surface::solid();
        expected.rect(list.highlight(row), [color; 4]);
        assert!(surfaces.iter().any(|s| s.vertices == expected.vertices));
    }
    view.pointer(&assets, None);
    let surfaces = assets.surfaces(&view, 128).unwrap();
    let mut hover = Surface::solid();
    hover.rect(rect, [0xff6ed1e1; 4]);
    assert!(!surfaces.iter().any(|s| s.vertices == hover.vertices));
    // A selected row retains its solid blue band even under the pointer.
    view.pointer(&assets, point);
    view.selected = Some(1);
    let surfaces = assets.surfaces(&view, 128).unwrap();
    let mut selected = Surface::solid();
    selected.rect(rect, [0xff288be1; 4]);
    assert!(surfaces.iter().any(|s| s.vertices == selected.vertices));
    assert!(!surfaces.iter().any(|s| s.vertices == hover.vertices));

    view.selected = None;
    for disabled in 0..3 {
        let mut data = inspection();
        data.permissions.convert = disabled != 0;
        data.owned = disabled != 1;
        view.inspection = Some(data);
        view.action_pending = (disabled == 2).then(|| mpsc::channel().1);
        view.pointer(&assets, point);
        let surfaces = assets.surfaces(&view, 128).unwrap();
        assert!(!surfaces.iter().any(|s| s.vertices == hover.vertices));
        assert!(!view.enabled_cursor_hover(&assets, point));
    }
}

#[test]
fn refurbish_short_lists_disable_scrollbar_and_full_lists_admit_blank_slot() {
    let assets = assets();
    let list = assets.conversion_list().unwrap();
    let visible = list.visible_rows();
    let bounds = assets.conversion_scrollbar();
    let arrows = ui::slider_arrows(bounds, true);
    let track = ui::slider_track(bounds, true);
    for count in [0, 1, visible - 1, visible, visible + 1, 40] {
        let mut data = inspection();
        data.conversions = (0..count)
            .map(|i| crate::business_operations::Conversion {
                kind: i as u32,
                label: 129,
                price: 100. + i as f32,
            })
            .collect();
        let mut view = View {
            mode: 3,
            inspection: Some(data),
            ..Default::default()
        };
        let enabled = count >= visible;
        let maximum = if enabled { count - visible + 1 } else { 0 };
        let surfaces = assets.surfaces(&view, 128).unwrap();
        let mut background = Surface::solid();
        let (rect, _) = ui::slider_background(track, true, enabled);
        background.rect(rect, [if enabled { 0xcc183088 } else { 0xcc444444 }; 4]);
        assert!(
            surfaces
                .iter()
                .any(|s| s.vertices.starts_with(&background.vertices))
        );
        for tag in if enabled { [105, 93] } else { [108, 96] } {
            assert!(
                surfaces
                    .iter()
                    .any(|s| s.pixels[0] == tag && !s.vertices.is_empty())
            );
        }
        let point = Some([(arrows[1][0] + arrows[1][2]) * 0.5, arrows[1][1] + 8.]);
        assert_eq!(view.enabled_cursor_hover(&assets, point), enabled);
        click(&mut view, &assets, arrows[1]);
        assert_eq!(view.scroll, usize::from(enabled));
        let point = Some([(track[0] + track[2]) * 0.5, track[1]]);
        assert_eq!(view.enabled_cursor_hover(&assets, point), enabled);
        view.mouse(&assets, point, true);
        let bottom = Some([(track[0] + track[2]) * 0.5, track[3] + 30.]);
        view.pointer(&assets, bottom);
        view.held_update(&assets);
        view.mouse(&assets, bottom, false);
        assert_eq!(view.scroll, maximum);
        if enabled {
            let surfaces = assets.surfaces(&view, 128).unwrap();
            assert_eq!(
                text(bold(&surfaces)).matches("Lamp Depot").count(),
                visible - 1
            );
            click(&mut view, &assets, list.highlight(visible - 2));
            assert_eq!(view.selected, Some(count - 1));
            view.selected = None;
            click(&mut view, &assets, list.highlight(visible - 1));
            assert_eq!(view.selected, None);
        }
        // Every real choice is selectable, including after either scroll clamp.
        for index in 0..count {
            view.scroll = index.min(maximum);
            let row = index - view.scroll;
            click(&mut view, &assets, list.highlight(row));
            assert_eq!(view.selected, Some(index));
        }
        view.scroll = usize::MAX;
        view.pointer(&assets, None);
        assert_eq!(view.scroll, maximum);
    }
}
#[test]
fn demolition_draws_white_header_and_quote_then_submits_demolition() {
    let assets = assets();
    let mut view = View {
        mode: 4,
        inspection: Some(inspection()),
        ..Default::default()
    };
    let surfaces = assets.surfaces(&view, 128).unwrap();
    let font = bold(&surfaces);
    assert_eq!(text(font), "ref: KiosksPrice to Flatten:$252.00");
    assert!(
        font.vertices[..11 * 6]
            .iter()
            .all(|v| v[3..6] == [1., 1., 1.])
    );
    assert!(
        surfaces
            .iter()
            .any(|s| s.pixels[0] == 76 && !s.vertices.is_empty())
    );
    click(&mut view, &assets, assets.layout.action);
    assert_eq!(
        view.action,
        Some(openmt2001::business_controls::Action::Demolish)
    );
}
#[test]
#[ignore = "requires supplied original panel/font/language assets"]
fn supplied_action_pages_build_through_production_surface_path() {
    let (assets, _) = super::original_assets();
    for mode in [2, 3, 4] {
        let view = View {
            mode,
            inspection: Some(inspection()),
            ..Default::default()
        };
        let surfaces = assets.surfaces(&view, 128).unwrap();
        assert!(
            surfaces
                .iter()
                .flat_map(|s| &s.vertices)
                .all(|v| v.iter().all(|c| c.is_finite()))
        );
        assert!(surfaces.iter().map(|s| s.vertices.len()).sum::<usize>() > 100);
    }
}

#[test]
fn trade_completion_cancels_subcontrol_input_and_reloads_inspection() {
    let assets = assets();
    let mut view = View {
        building: Some(17),
        mode: 2,
        info: 1,
        inspection: Some(inspection()),
        ..Default::default()
    };
    let p = Some([
        (assets.layout.action[0] + assets.layout.action[2]) / 2.,
        (assets.layout.action[1] + assets.layout.action[3]) / 2.,
    ]);
    view.mouse(&assets, p, true);
    assert!(view.captured());
    view.trade_completed(16);
    assert!(view.captured());
    assert!(!view.refresh);
    view.trade_completed(17);
    assert!(!view.captured());
    assert_eq!(view.mode, 0);
    assert_eq!(view.info, 0);
    assert!(view.refresh);
    view.mouse(&assets, p, false);
    assert!(view.action.is_none());
    assert_eq!(view.take_tutorial_control(), None);
}

#[test]
fn refurbish_names_use_rich_text_origin_at_each_scroll_offset() {
    let assets = assets();
    let list = assets.conversion_list().unwrap();
    for (count, scroll) in [(1, 0), (40, 0), (40, 40 - list.visible_rows() + 1)] {
        let mut data = inspection();
        data.conversions = (0..count)
            .map(|i| crate::business_operations::Conversion {
                kind: i as u32,
                label: 129,
                price: 100. + i as f32,
            })
            .collect();
        let view = View {
            mode: 3,
            scroll,
            inspection: Some(data),
            ..Default::default()
        };
        let surfaces = assets.surfaces(&view, 128).unwrap();
        let font = bold(&surfaces);
        // Header first, followed by the first visible name. Compare a full-size
        // glyph at the rich-text origin, not a resolution-specific capture.
        let header_glyphs = "ref: Kiosks".len();
        let actual =
            &font.vertices[header_glyphs * 6..(header_glyphs + assets.strings[129].len()) * 6];
        for (index, glyph) in actual.as_chunks::<6>().0.iter().enumerate() {
            // Invented 4x8 glyphs advance three units from logical (35,123).
            assert_eq!(&glyph[5][..2], &[34.5 + index as f32 * 3., 122.5]);
            assert_eq!(glyph[1][0] - glyph[0][0], 4.);
            assert_eq!(glyph[0][1] - glyph[5][1], 8.);
        }
    }
}

#[test]
fn refurbish_action_uses_active_bank_for_every_button_state() {
    let mut assets = assets();
    // Invented bank dimensions deliberately differ after integer normalization.
    assets.action_buttons = [[73, 21], [121, 37], [169, 51]].map(|size| {
        [76, 77, 78, 143].map(|tag| {
            let mut image = tagged(tag);
            [image.width, image.height] = size;
            image
        })
    });
    for display in [
        [640, 480],
        [800, 600],
        [1024, 768],
        [1280, 960],
        [1600, 1200],
        [1024, 768],
    ] {
        assets.update_display(display);
        let (bank, divisor) = ui::resolution_bank(display);
        let image = &assets.action_buttons[bank][0];
        let size = [
            image.width * 640 / divisor[0],
            image.height * 480 / divisor[1],
        ];
        let expected_bounds = Layout::new(assets.bounds, size).action;
        assert_eq!(assets.layout.action, expected_bounds);
        for (selected, hovered, pressed, tag) in [
            (None, None, None, 143),
            (Some(0), None, None, 76),
            (Some(0), Some(6), None, 77),
            (Some(0), Some(6), Some(6), 78),
        ] {
            let mut view = View {
                mode: 3,
                selected,
                hovered,
                pressed,
                inspection: Some(inspection()),
                ..Default::default()
            };
            let surfaces = assets.surfaces(&view, 128).unwrap();
            let action = surfaces
                .iter()
                .find(|s| s.pixels[0] == tag && !s.vertices.is_empty())
                .unwrap();
            assert_eq!([action.width, action.height], [image.width, image.height]);
            let mut expected = Surface::solid();
            quad(&mut expected, expected_bounds, 0xffffffff);
            assert_eq!(action.vertices, expected.vertices);
            click(&mut view, &assets, expected_bounds);
            assert_eq!(view.action.is_some(), selected.is_some());
        }
    }
}

#[test]
fn refurbish_wrapping_adds_rows_without_scaling_names_or_quotes() {
    for display in [[640, 480], [800, 600], [1024, 768]] {
        let mut assets = assets();
        assets.bounds = [32.75, 20.5, 112.75, 153.];
        assets.action_buttons = std::array::from_fn(|_| {
            std::array::from_fn(|_| {
                let mut image = Surface::solid();
                image.width = 100;
                image.height = 12;
                image
            })
        });
        assets.update_display(display);
        for (id, name) in [
            (129, "AAAAAA BBBBBB CCCCCC DDDDDD"),
            (130, "EEEEEE FFFFFF GGGGGG"),
            (131, "HH"),
        ] {
            assets.strings[id] = ascii(name);
        }
        let mut data = inspection();
        data.conversions = (0..3)
            .map(|i| crate::business_operations::Conversion {
                kind: i,
                label: 129 + i,
                price: (i + 1) as f32 * 100.,
            })
            .collect();
        let mut view = View {
            mode: 3,
            inspection: Some(data),
            ..Default::default()
        };
        for (scroll, expected, probes) in [
            (
                0,
                "AAAAAA BBBBBB CCCCCCDDDDDD$100.00EEEEEE FFFFFF GGGGGG",
                vec![
                    (0, [34.5, 123.5]),
                    (20, [34.5, 133.5]),
                    (26, [71.5, 133.5]),
                    (33, [34.5, 143.5]),
                ],
            ),
            (
                1,
                "DDDDDD$100.00EEEEEE FFFFFF GGGGGG$200.00",
                vec![(0, [34.5, 123.5]), (13, [34.5, 133.5]), (33, [71.5, 143.5])],
            ),
            (
                2,
                "EEEEEE FFFFFF GGGGGG$200.00HH$300.00",
                vec![(0, [34.5, 123.5]), (20, [71.5, 133.5]), (27, [34.5, 143.5])],
            ),
        ] {
            view.scroll = scroll;
            let output = assets.surfaces(&view, 128).unwrap();
            let glyphs = bold(&output)
                .vertices
                .as_chunks::<6>()
                .0
                .iter()
                .filter(|q| q[5][1] >= 123.5)
                .collect::<Vec<_>>();
            let actual = glyphs
                .iter()
                .map(|q| (q[0][6] as u8 + 32) as char)
                .collect::<String>();
            assert_eq!(
                actual, expected,
                "physical rows at {display:?}, scroll {scroll}"
            );
            for (i, origin) in probes {
                assert_eq!(&glyphs[i][5][..2], &origin);
            }
            for q in glyphs {
                assert_eq!(q[1][0] - q[0][0], 4.);
                assert_eq!(q[0][1] - q[5][1], 8.);
            }
        }
        view.scroll = 0;
        assert_eq!(
            view.cursor_target(&assets, Some([40., 136.])),
            None,
            "continuation row is not enabled"
        );
        view.mouse(&assets, Some([42., 147.]), true);
        view.held_update(&assets);
        view.mouse(&assets, Some([42., 147.]), false);
        assert_eq!(view.selected, Some(1));
        view.scroll = 999;
        view.pointer(&assets, None);
        assert_eq!(
            view.scroll, 3,
            "five physical rows, three visible, plus final blank"
        );
        assert_eq!(
            view.cursor_target(&assets, Some([40., 126.])),
            None,
            "quote-only row is not enabled"
        );
        view.mouse(&assets, Some([42., 137.]), true);
        view.held_update(&assets);
        view.mouse(&assets, Some([42., 137.]), false);
        assert_eq!(view.selected, Some(2));
    }
}

#[test]
fn refurbish_quotes_wrap_at_full_width_and_keep_oversize_glyphs() {
    let mut assets = assets();
    assets.bounds = [32., 20., 112., 300.];
    assets.layout = Layout::new(assets.bounds, [64, 16]);
    assets.strings[129] = ascii("AA");
    assets.strings[130] = ascii("BB");
    assets.strings[2243] = ascii("QQQQQQ QQQQQQ QQQQQQ");
    assets.palette[0] = 0xff123456;
    assets.palette[9] = 0xffabcdef;
    let mut data = inspection();
    data.conversions[0].price = 100.;
    data.conversions[1].price = 200.;
    let view = View {
        mode: 3,
        inspection: Some(data),
        ..Default::default()
    };
    let output = assets.surfaces(&view, 128).unwrap();
    let glyphs = bold(&output)
        .vertices
        .as_chunks::<6>()
        .0
        .iter()
        .filter(|q| q[5][1] >= 122.5)
        .collect::<Vec<_>>();
    // Each quote wraps after two six-letter words. The first quote row
    // shares its name row (6 + 39 <= 62); the second adds a physical row.
    let encoded = glyphs
        .iter()
        .map(|q| (q[0][6] as u8 + 32) as char)
        .collect::<String>();
    assert_eq!(
        encoded,
        "AAQQQQQQ QQQQQQQQQQQQ100.00BBQQQQQQ QQQQQQQQQQQQ200.00"
    );
    assert_eq!(&glyphs[0][5][..2], &[34.5, 122.5]);
    assert_eq!(&glyphs[2][5][..2], &[53.5, 122.5]);
    assert_eq!(&glyphs[15][5][..2], &[56.5, 132.5]);
    assert_eq!(&glyphs[27][5][..2], &[34.5, 142.5]);
    assert_eq!(&glyphs[2][0][3..6], &[18. / 255., 52. / 255., 86. / 255.]);
    assert_eq!(
        &glyphs[15][0][3..6],
        &[171. / 255., 205. / 255., 239. / 255.]
    );
    assert!(
        glyphs
            .iter()
            .all(|q| q[1][0] - q[0][0] == 4. && q[0][1] - q[5][1] == 8.)
    );
    // An indivisible quote wider than the column keeps its native size;
    // its left edge may extend beyond the list rather than being clipped.
    assets.strings[2243] = ascii("QQQQQQQQQQQQQQQQQQQQQQQQ");
    let output = assets.surfaces(&view, 128).unwrap();
    let glyphs = bold(&output)
        .vertices
        .as_chunks::<6>()
        .0
        .iter()
        .filter(|q| q[5][1] >= 122.5)
        .collect::<Vec<_>>();
    assert_eq!(&glyphs[2][5][..2], &[3.5, 132.5]);
    assert!(
        glyphs
            .iter()
            .all(|q| q[1][0] - q[0][0] == 4. && q[0][1] - q[5][1] == 8.)
    );
}
