//! Board-version panel: native492090 layout,492380 selection,492590 accept.
use super::*;

// 0x42e430 fills text with palette entry 9 (0x5362ac), the shared hover RGB,
// then changes the hovered row to entry 0 (white) at 0x42e951.
const ROW_TEXT_COLOR: u32 = openmt2001::frontend_list::HOVER_COLOR | 0xff000000;
// The hover band is entry 9 again; 0x42ea7e pulses its alpha. Use the shared
// list hover so every frontend list gains the pulse together.

impl Assets {
    #[cfg(any(test, feature = "test-support"))]
    pub fn board_point_for_test(&self, name: crate::board_selection::Name) -> Option<[f32; 2]> {
        let row = self.boards.iter().position(|entry| entry.name == name)?;
        let bounds = self.board_row_bounds(row);
        Some([bounds[0] + 2., bounds[1]])
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_board_list_for_test(&mut self, boards: Vec<crate::board_selection::Entry>) {
        self.boards = boards;
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn board_scroll_bounds_for_test(&self) -> [f32; 4] {
        self.board_scroll_bounds()
    }

    // 0x42e430 paints full-pitch bands two units below the list origin.
    // Share those rectangles with hover/click input, including the row edges.
    fn board_row_bounds(&self, visible_row: usize) -> [f32; 4] {
        let [l, t, r, _] = self.panel(Page::Board).regions[2];
        let top = t + visible_row as f32 * self.board_pitch + 2.;
        [l, top, r - 16., top + self.board_pitch]
    }

    pub(super) fn board_visible_rows(&self) -> usize {
        let r = self.panel(Page::Board).regions[2];
        (((r[3] - r[1]) / self.board_pitch) as usize).max(1)
    }
    pub(super) fn board_scroll_bounds(&self) -> [f32; 4] {
        let [_, t, r, b] = self.panel(Page::Board).regions[2];
        [r - 16., t.trunc(), r, t.trunc() + (b - t).trunc()]
    }
    pub(super) fn prepare_board(
        &self,
        renderer: &Renderer,
        counter: u32,
        selected: Option<usize>,
        scroll: usize,
        hovered: Option<Button>,
        pressed: Option<Button>,
    ) -> Result<PreparedScene, String> {
        let surfaces = self.board_surfaces(counter, selected, scroll, hovered, pressed)?;
        let draws = self
            .panel(Page::Board)
            .base
            .iter()
            .chain(&surfaces)
            .map(Surface::draw)
            .collect::<Vec<_>>();
        renderer.prepare(&draws, VIEW, None)
    }
    fn board_surfaces(
        &self,
        counter: u32,
        selected: Option<usize>,
        scroll: usize,
        hovered: Option<Button>,
        pressed: Option<Button>,
    ) -> Result<Vec<Surface>, String> {
        let regions = &self.panel(Page::Board).regions;
        let mut art = Surface::solid();
        let mut title = self.fonts.clone();
        let mut text = self.font3.clone();
        let mut actions = self.font1.clone();
        art.rect(regions[0], [0xff6e04ab, 0xff6e04ab, 0x806e04ab, 0x806e04ab]);
        // 0x4924f8..0x492523: the list heading fades from opaque to alpha 128.
        art.rect(regions[1], [0xff909090, 0xff909090, 0x80909090, 0x80909090]);
        crate::ui::text_widget_style9(
            &mut title,
            &self.tab,
            self.label(1568),
            regions[0],
            0xffffffff,
        )?;
        crate::ui::text_widget_style9(
            &mut text,
            &self.tab3,
            self.label(1569),
            regions[1],
            0xffffffff,
        )?;
        let [l, t, r, b] = regions[2];
        art.rect([l, t, r, b + 2.], [0xbb000a28; 4]);
        for (row, entry) in self
            .boards
            .iter()
            .enumerate()
            .skip(scroll)
            .take(self.board_visible_rows())
        {
            let bounds = self.board_row_bounds(row - scroll);
            let is_hovered = hovered == Some(Button::BoardRow(row));
            if selected == Some(row) || is_hovered {
                art.rect(
                    bounds,
                    [if is_hovered {
                        openmt2001::frontend_list::hover_color(counter)
                    } else {
                        openmt2001::frontend_list::SELECTED_COLOR
                    }; 4],
                );
            }
            // Preserve the text placement; style 0 supplies its own inset.
            let text_bounds = [bounds[0], bounds[1] - 2., bounds[2], bounds[3] - 2.];
            crate::ui::text_widget_style0(
                &mut text,
                &self.tab3,
                &entry.label,
                text_bounds,
                if is_hovered {
                    0xffffffff
                } else {
                    ROW_TEXT_COLOR
                },
            )?;
        }
        let mut icons = Vec::new();
        let point = |button| match button {
            Some(Button::BoardUp) => Some([r - 8., t + 8.]),
            Some(Button::BoardDown) => Some([r - 8., b - 8.]),
            _ => None,
        };
        crate::ui::Slider {
            bounds: self.board_scroll_bounds(),
            vertical: true,
            value: scroll as f32,
            range: [
                0.,
                self.boards.len().saturating_sub(self.board_visible_rows()) as f32,
            ],
            pointer: point(hovered),
            pressed: point(pressed),
        }
        .paint(&mut art, &mut icons, &self.slider_textures);
        let ok = regions[4];
        self.button_surface(
            &mut art,
            ok,
            [80, 148, 34],
            hovered == Some(Button::Back),
            pressed == Some(Button::Back),
        )?;
        crate::ui::text_widget_style9(&mut actions, &self.tab1, self.label(1435), ok, 0xffffffff)?;
        let mut surfaces = vec![art];
        surfaces.extend(icons);
        surfaces.extend(title);
        surfaces.extend(text);
        surfaces.extend(actions);
        Ok(surfaces)
    }
}
impl View {
    pub fn board_language(
        &self,
        installer: &Path,
    ) -> Result<openmt2001::packed_language::PackedLanguage, String> {
        self.board.language(installer)
    }

    pub fn set_board(&mut self, board: crate::board_selection::Name) {
        self.board = board;
        self.saved_board = board;
    }
    pub fn persist_board(&mut self, options: &Path) -> Result<(), String> {
        if self.board != self.saved_board
            || !options
                .with_extension("board")
                .try_exists()
                .map_err(|e| e.to_string())?
        {
            self.board.save(options)?;
            self.saved_board = self.board;
        }
        Ok(())
    }
    /// The captured vertical arrow uses the same mode-4 pause/rate as Save
    /// and Load. Both arrow regions admit its pulse; release is silent.
    pub(super) fn service_board_arrow_repeat(
        &mut self,
        assets: &Assets,
        pointer: Option<[f32; 2]>,
    ) {
        let ticks = self.ui_tick.wrapping_sub(self.board_arrow_tick);
        self.board_arrow_tick = self.ui_tick;
        if self.page != Some(Page::Board) || !self.button_down {
            return;
        }
        let arrow = pointer
            .and_then(|point| self.board_hit(assets, point))
            .filter(|hit| matches!(hit, Button::BoardUp | Button::BoardDown));
        let mut remaining = ticks;
        // 0x43c8e0 may first dispatch phase 5 after a press outside controls.
        // Acquire only on an owed UI sample, without displacing a captured child.
        if !self.board_arrow_repeat.active() {
            if ticks == 0 || self.pressed.is_some() || arrow.is_none() {
                return;
            }
            self.pressed = arrow;
            self.board_arrow_repeat.press();
            self.scroll_boards(
                assets,
                if arrow == Some(Button::BoardUp) {
                    1
                } else {
                    -1
                },
            );
            remaining -= 1;
        }
        let over_arrow = arrow.is_some();
        for _ in 0..remaining {
            if self.board_arrow_repeat.held() && over_arrow {
                self.scroll_boards(
                    assets,
                    if self.pressed == Some(Button::BoardUp) {
                        1
                    } else {
                        -1
                    },
                );
            }
        }
    }

    pub fn scroll_boards(&mut self, assets: &Assets, delta: i32) {
        if self.page == Some(Page::Board) {
            self.board_scroll = (self.board_scroll as i64 - i64::from(delta)).clamp(
                0,
                assets
                    .boards
                    .len()
                    .saturating_sub(assets.board_visible_rows()) as i64,
            ) as usize;
            self.shown = None;
        }
    }
    pub(super) fn board_hit(&self, assets: &Assets, pointer: [f32; 2]) -> Option<Button> {
        let regions = &assets.panel(Page::Board).regions;
        if ui_mesh::parent_hit(regions[4], pointer, [0.; 2]) {
            return Some(Button::Back);
        }
        let [l, t, r, b] = regions[2];
        let [x, y] = pointer;
        if x < l || x > r || y < t || y > b + 2. {
            return None;
        }
        if x >= r - 16. {
            return Some(if y < t + 16. {
                Button::BoardUp
            } else if y > b - 16. {
                Button::BoardDown
            } else {
                Button::BoardTrack
            });
        }
        (0..assets.board_visible_rows())
            .take(assets.boards.len().saturating_sub(self.board_scroll))
            .find(|&row| {
                let [l, t, r, b] = assets.board_row_bounds(row);
                x >= l && x < r && y >= t && y < b
            })
            .map(|row| Button::BoardRow(self.board_scroll + row))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board_selection::{self, Name};
    use openmt2001::packed_language::PackedLanguage;

    fn click(view: &mut View, assets: &Assets, point: [f32; 2]) {
        let mut audio = Levels::default();
        view.mouse(assets, Some(point), true, &mut audio);
        view.mouse(assets, Some(point), false, &mut audio);
    }
    fn center(bounds: [f32; 4]) -> [f32; 2] {
        [(bounds[0] + bounds[2]) / 2., (bounds[1] + bounds[3]) / 2.]
    }
    fn write_language(path: &Path, rows: &[&[u8]]) {
        fs::create_dir_all(path).unwrap();
        fs::write(
            path.join("tycoon.off"),
            rows.iter()
                .flat_map(|row| (row.len() as u16).to_le_bytes())
                .collect::<Vec<_>>(),
        )
        .unwrap();
        fs::write(path.join("tycoon.bin"), rows.concat()).unwrap();
        fs::write(path.join("board.prm"), b"// synthetic board").unwrap();
    }

    fn list_assets() -> Assets {
        let mut assets = super::super::settings_draw_tests::synthetic_assets();
        // The enabled vertical up arrow uses texture 105.
        assets.slider_textures.push(Surface::solid());
        assets.boards = [b"aaa", b"bbb", b"ccc", b"ddd", b"eee"]
            .into_iter()
            .map(|name| board_selection::Entry {
                name: Name::parse(name).unwrap(),
                label: vec![33],
            })
            .collect();
        assets.panels[Page::Board.index()].regions = vec![
            [10., 10., 610., 50.],
            [170., 120., 455., 140.],
            [170., 140., 455., 173.],
            [0.; 4],
            [270., 370., 360., 400.],
        ];
        assets
    }

    #[test]
    fn board_arrow_acquires_an_existing_hold_only_on_a_ui_tick() {
        let assets = list_assets();
        let mut view = View {
            page: Some(Page::Board),
            ..View::default()
        };
        let mut levels = Levels::default();
        let down = Some(center(
            crate::ui::slider_arrows(assets.board_scroll_bounds(), true)[1],
        ));
        view.mouse(&assets, None, true, &mut levels);
        view.drag(&assets, down, &mut levels);
        assert_eq!(view.board_scroll, 0, "motion alone cannot acquire an arrow");
        view.mouse(&assets, down, false, &mut levels);
        view.observe_ui_tick(1);
        view.drag(&assets, down, &mut levels);
        assert_eq!(view.board_scroll, 0, "unserviced tap is inert");
        view.mouse(&assets, None, true, &mut levels);
        view.drag(&assets, down, &mut levels);
        view.observe_ui_tick(2);
        view.drag(&assets, down, &mut levels);
        assert_eq!(view.board_scroll, 1, "first held entry pulses");
        let pause = u32::from(openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS);
        view.observe_ui_tick(2 + pause);
        view.drag(&assets, down, &mut levels);
        assert_eq!(view.board_scroll, 1);
        view.observe_ui_tick(3 + pause);
        view.drag(&assets, down, &mut levels);
        assert_eq!(
            view.board_scroll, 2,
            "captured entry starts the ordinary repeat delay"
        );
        view.mouse(&assets, None, false, &mut levels);
    }

    #[test]
    fn board_arrows_repeat_from_elapsed_input_ticks_and_release_silently() {
        let mut assets = list_assets();
        assets.boards = (0..80)
            .map(|index| board_selection::Entry {
                name: Name::parse(format!("q{index:02}").as_bytes()).unwrap(),
                label: vec![33],
            })
            .collect();
        let bounds = assets.board_scroll_bounds();
        let arrows = crate::ui::slider_arrows(bounds, true);
        let pause = u32::from(openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS);
        for part in 0..2 {
            let mut view = View {
                page: Some(Page::Board),
                ..View::default()
            };
            let mut audio = Levels::default();
            view.scroll_boards(&assets, -20);
            let step = |v| if part == 0 { v - 1 } else { v + 1 };
            let point = Some(center(arrows[part]));
            view.mouse(&assets, point, true, &mut audio);
            let mut expected = step(20);
            assert_eq!(view.board_scroll, expected, "press steps immediately");
            for tick in 1..=pause {
                view.observe_ui_tick(tick);
                view.drag(&assets, point, &mut audio);
                assert_eq!(view.board_scroll, expected, "initial repeat pause");
            }
            view.observe_ui_tick(pause + 1);
            view.drag(&assets, point, &mut audio);
            expected = step(expected);
            assert_eq!(view.board_scroll, expected, "held repeat starts");
            view.drag(&assets, point, &mut audio);
            assert_eq!(view.board_scroll, expected, "same tick cannot repeat twice");
            view.observe_ui_tick(pause + 4);
            view.drag(&assets, point, &mut audio);
            for _ in 0..3 {
                expected = step(expected);
            }
            assert_eq!(view.board_scroll, expected, "elapsed ticks catch up");
            view.observe_ui_tick(pause + 5);
            view.drag(&assets, None, &mut audio);
            assert_eq!(view.board_scroll, expected, "off-arrow hold is silent");
            view.observe_ui_tick(pause + 6);
            view.drag(&assets, Some(center(arrows[1 - part])), &mut audio);
            expected = step(expected);
            assert_eq!(
                view.board_scroll, expected,
                "opposite hover retains pressed direction"
            );
            view.mouse(&assets, point, false, &mut audio);
            view.observe_ui_tick(pause + 7);
            view.drag(&assets, point, &mut audio);
            assert_eq!(view.board_scroll, expected, "release does not step");
            view.mouse(&assets, point, true, &mut audio);
            expected = step(expected);
            view.cancel_input();
            view.observe_ui_tick(pause * 3);
            view.drag(&assets, point, &mut audio);
            assert_eq!(
                view.board_scroll, expected,
                "focus cancellation ends repeat"
            );
        }
    }

    fn rgb(color: u32) -> [f32; 3] {
        [16, 8, 0].map(|shift| ((color >> shift) & 255) as f32 / 255.)
    }

    #[test]
    fn board_rows_stage_silently_and_only_ok_applies_the_board() {
        let assets = list_assets();
        let mut view = View {
            page: Some(Page::Board),
            ..View::default()
        };
        let original = view.board;
        let row = center(assets.board_row_bounds(1));
        let mut audio = Levels::default();
        view.mouse(&assets, Some(row), true, &mut audio);
        assert_eq!(view.board_row, Some(1));
        assert_eq!(view.board, original);
        assert!(
            !view.pointer_click_cue(&assets, Some(row)),
            "list rows are silent (0x42eae0)"
        );
        view.mouse(&assets, None, false, &mut audio);
        assert_eq!(view.board_row, Some(1));
        assert_eq!(view.board, original);
        assert!(!view.pointer_click_cue(&assets, None));
        let ok = center(assets.panel(Page::Board).regions[4]);
        view.mouse(&assets, Some(ok), true, &mut audio);
        assert!(view.pointer_click_cue(&assets, Some(ok)));
        assert_eq!(view.board, original, "OK waits for release");
        view.mouse(&assets, Some(ok), false, &mut audio);
        assert_eq!(view.board, assets.boards[1].name);
    }

    #[test]
    fn board_list_heading_fades_from_opaque_left_to_half_opaque_right() {
        let assets = list_assets();
        let surfaces = assets.board_surfaces(0, None, 0, None, None).unwrap();
        let art = &surfaces[0];
        let [l, t, r, b] = assets.panel(Page::Board).regions[1];
        assert_eq!(
            art.vertices[6..12]
                .iter()
                .map(|v| [v[0], v[1]])
                .collect::<Vec<_>>(),
            [[l, t], [l, b], [r, b], [l, t], [r, b], [r, t]]
        );
        assert!(art.vertices[6..12].iter().all(|v| v[3..6] == rgb(0x909090)));
        assert_eq!(&art.alpha[6..12], &[255, 255, 128, 255, 128, 128]);
    }

    #[test]
    fn board_hover_draw_uses_the_full_interface_counter_cycle() {
        let assets = list_assets();
        let draw = |counter| {
            assets
                .board_surfaces(counter, None, 0, Some(Button::BoardRow(1)), None)
                .unwrap()
                .remove(0)
        };
        for tick in 0..32 {
            let art = draw(tick);
            let hover_alpha = |art: &Surface| {
                art.vertices
                    .iter()
                    .zip(&art.alpha)
                    .filter(|(v, _)| v[3..6] == rgb(openmt2001::frontend_list::HOVER_COLOR))
                    .map(|(_, a)| *a)
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                hover_alpha(&art),
                [openmt2001::frontend_list::pulse_alpha(tick); 6]
            );
            assert_eq!(hover_alpha(&art), hover_alpha(&draw(tick + 32)));
            assert_ne!(hover_alpha(&art), hover_alpha(&draw(tick + 1)));
            assert_eq!(art.vertices, draw(tick + 1).vertices);
        }
    }

    #[test]
    fn board_hover_invalidates_only_animated_cached_rows() {
        let state = MenuState {
            page: Page::Board,
            hovered: Some(Button::BoardRow(1)),
            pressed: None,
            levels: Levels::default(),
            graphics: GraphicsLevels::default(),
            gameplay: GameplayLevels::default(),
            reset_enabled: true,
        };
        let mut view = View {
            shown: Some(state),
            ..View::default()
        };
        view.observe_ui_tick(32);
        assert_eq!(view.shown, Some(state), "same alpha keeps cached geometry");
        view.observe_ui_tick(15);
        assert!(view.shown.is_none());
        let idle = MenuState {
            hovered: None,
            ..state
        };
        view.shown = Some(idle);
        view.observe_ui_tick(16);
        assert_eq!(view.shown, Some(idle), "idle lists keep cached geometry");
    }

    #[test]
    fn board_rows_paint_cyan_text_and_hover_with_white_text() {
        let assets = list_assets();
        for hovered in [None, Some(Button::BoardRow(2)), Some(Button::BoardRow(3))] {
            let surfaces = assets.board_surfaces(0, Some(3), 1, hovered, None).unwrap();
            let art = &surfaces[0];
            let bar = |visible_row, color| {
                let [l, t, r, b] = assets.board_row_bounds(visible_row);
                let at = art
                    .vertices
                    .as_chunks::<6>()
                    .0
                    .iter()
                    .position(|quad| {
                        quad.iter().map(|v| [v[0], v[1]]).eq([
                            [l, t],
                            [l, b],
                            [r, b],
                            [l, t],
                            [r, b],
                            [r, t],
                        ]) && quad.iter().all(|v| v[3..6] == rgb(color))
                    })
                    .expect("full-pitch row band");
                assert_eq!(&art.alpha[at * 6..at * 6 + 6], &[(color >> 24) as u8; 6]);
            };
            bar(
                2,
                if hovered == Some(Button::BoardRow(3)) {
                    openmt2001::frontend_list::hover_color(0)
                } else {
                    0xff288be1
                },
            );
            if hovered == Some(Button::BoardRow(2)) {
                bar(1, openmt2001::frontend_list::hover_color(0));
            }
            // The last four surfaces are the list's two font pages and Ok's.
            let text = &surfaces[surfaces.len() - 4..surfaces.len() - 2];
            let glyphs = text
                .iter()
                .flat_map(|s| s.vertices.as_chunks::<6>().0)
                .collect::<Vec<_>>();
            assert_eq!(glyphs.len(), 4, "list heading and three visible rows");
            for (row, glyph) in (1..=3).zip(&glyphs[1..]) {
                let expected = if hovered == Some(Button::BoardRow(row)) {
                    0xffffffff
                } else {
                    0xff6ed1e1
                };
                assert!(glyph.iter().all(|v| v[3..6] == rgb(expected)), "row {row}");
            }
            assert!(
                text.iter()
                    .flat_map(|s| &s.alpha)
                    .all(|alpha| *alpha == 255)
            );
        }
    }

    #[test]
    fn board_hover_and_click_share_drawn_row_edges_after_scrolling() {
        let assets = list_assets();
        assert_eq!(assets.board_row_bounds(0), [170., 142., 439., 153.]);
        assert_eq!(assets.board_row_bounds(2), [170., 164., 439., 175.]);
        for scroll in [0, 1, 2] {
            let mut view = View {
                page: Some(Page::Board),
                board_scroll: scroll,
                ..View::default()
            };
            for visible_row in 0..3 {
                let row = scroll + visible_row;
                let [l, t, _, b] = assets.board_row_bounds(visible_row);
                for y in [t, b - 1., b - 0.01] {
                    let pointer = [l + 2., y];
                    assert_eq!(
                        view.hit(&assets, Page::Board, pointer),
                        Some(Button::BoardRow(row))
                    );
                    click(&mut view, &assets, pointer);
                    assert_eq!(view.board_row, Some(row), "row {row} at y={y}");
                }
            }
            assert_eq!(view.board_hit(&assets, [180., 141.99]), None, "top padding");
            assert_eq!(
                view.board_hit(&assets, [180., 175.]),
                None,
                "below last drawn row"
            );
        }
    }

    #[test]
    fn board_settings_route_accept_cancel_scroll_and_profile_reload_change_city_name_source() {
        let scratch_root = openmt2001::fixtures::ScratchDirectory::new("BOARD_SETTINGS");
        let root = scratch_root.0.clone();
        let us = Name::parse(b"usa").unwrap();
        let other = Name::parse(b"synthetic").unwrap();
        write_language(
            &us.directory(&root),
            &[b"map", b"Country A", b"$", b"L", b"First Street"],
        );
        write_language(
            &other.directory(&root),
            &[b"map", b"Country B", b"kr", b"R", b"Second Street"],
        );
        let mut assets = super::super::settings_draw_tests::synthetic_assets();
        assets.boards = board_selection::catalog(&root).unwrap();
        assert_eq!(
            assets.boards.iter().map(|b| b.name).collect::<Vec<_>>(),
            [other, us]
        );
        assets.panels[Page::Board.index()].regions = vec![
            [10., 10., 610., 50.],
            [170., 120., 455., 140.],
            [170., 140., 455., 151.],
            [0.; 4],
            [270., 370., 360., 400.],
        ];
        let board_button = center(assets.bounds(Page::Main, Button::Board).unwrap());
        let mut view = View::default();
        view.set_board(us);
        let initial_profile = crate::profile_settings::profile_path(&root, b"Initial");
        view.persist_board(&initial_profile).unwrap();
        assert_eq!(
            Name::load(&initial_profile).unwrap(),
            us,
            "new profiles freeze their installed default too"
        );
        view.open_in_game();
        click(&mut view, &assets, board_button);
        assert_eq!(view.page, Some(Page::Main), "running city forbids Board");
        view.open();
        click(&mut view, &assets, board_button);
        assert_eq!(view.page, Some(Page::Board));
        assert_eq!(view.board_row, Some(1));
        assert_eq!(view.board_scroll, 1);
        view.scroll_boards(&assets, 1);
        let mut audio = Levels::default();
        view.mouse(&assets, Some([180., 145.]), true, &mut audio);
        assert_eq!(view.board_row, Some(0), "native list stages on mouse-down");
        assert_eq!(view.board, us);
        view.mouse(&assets, Some([10., 10.]), false, &mut audio);
        view.back();
        assert_eq!(view.board, us, "Escape cancels staged row");
        click(&mut view, &assets, board_button);
        view.scroll_boards(&assets, 1);
        click(&mut view, &assets, [180., 145.]);
        assert_eq!(view.board, us, "row selection waits for Ok");
        click(
            &mut view,
            &assets,
            center(assets.bounds(Page::Board, Button::Back).unwrap()),
        );
        assert_eq!(view.page, Some(Page::Main));
        assert_eq!(view.board, other);
        let profile = crate::profile_settings::profile_path(&root, b"Alice");
        view.persist_board(&profile).unwrap();
        let mut restored = View::default();
        restored.set_board(Name::load(&profile).unwrap());
        let language = restored.board_language(&root).unwrap(); // same source used by Intro::sync_board_names
        let mut city_strings = vec![Vec::new(); 2246];
        board_selection::overlay(&mut city_strings, &language).unwrap();
        let mut shared = PackedLanguage::parse(&[0; 2246 * 2], Vec::new()).unwrap();
        shared.overlay(2242, &language).unwrap();
        assert_eq!(shared.row(2245).unwrap(), b"Second Street");
        assert_eq!(shared.row(2243).unwrap(), b"kr");
        assert_eq!(city_strings[2245], b"Second Street");
        assert_eq!(city_strings[2243], b"kr");
        assert_eq!(city_strings[2244], b"R");
        assert_eq!(
            Name::load(&crate::profile_settings::profile_path(&root, b"Bob")).unwrap(),
            Name::initial()
        );
        assert!(Name::parse(b"../outside").is_err());
        assert!(Name::parse(b"").is_err());
        let mut shorter = city_strings[..2245].to_vec();
        board_selection::overlay(&mut shorter, &language).unwrap();
        assert_eq!(shorter[2245], b"Second Street");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "requires supplied original board languages, settings mesh and v1.4 executable"]
    fn original_board_catalog_and_german_selection_use_supplied_names() {
        let installer = openmt2001::fixtures::path("INSTALLER");
        let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
        let directory = read("ARCHIVE_DIR");
        let archive = read("ARCHIVE_BIN");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let language = openmt2001::fixtures::path("LANGUAGE");
        let assets = Assets::load(&index, &archive, &installer, &language).unwrap();
        let mut view = View::default();
        view.open();
        click(
            &mut view,
            &assets,
            center(assets.bounds(Page::Main, Button::Board).unwrap()),
        );
        let german = Name::parse(b"ger").unwrap();
        let row = assets.boards.iter().position(|b| b.name == german).unwrap();
        view.scroll_boards(&assets, 100);
        let bounds = assets.panel(Page::Board).regions[2];
        click(
            &mut view,
            &assets,
            [
                bounds[0] + 2.,
                bounds[1] + row as f32 * assets.board_pitch + 2.,
            ],
        );
        click(
            &mut view,
            &assets,
            center(assets.bounds(Page::Board, Button::Back).unwrap()),
        );
        assert_eq!(view.board, german);
        let packed = view.board_language(&installer).unwrap();
        let mut localized = PackedLanguage::load(&language.join("tycoon")).unwrap();
        localized.overlay(2242, &packed).unwrap();
        let dictionary = localized.row(0).unwrap();
        assert!(localized.rows().iter().skip(2242).any(|row| {
            row.iter()
                .map(|glyph| dictionary.iter().position(|b| b == glyph).unwrap() as u8 + 32)
                .collect::<Vec<_>>()
                == b"Goethestra\xdfe"
        }));
        assert_eq!(assets.boards[row].label, packed.row(1).unwrap());
        // USA is near the bottom;492380 scrolls enough to make it visible.
        view.set_board(Name::parse(b"usa").unwrap());
        click(
            &mut view,
            &assets,
            center(assets.bounds(Page::Main, Button::Board).unwrap()),
        );
        assert_eq!(
            view.board_scroll,
            assets.boards.len() - assets.board_visible_rows()
        );
        assert_eq!(
            assets.boards[view.board_scroll].name,
            Name::parse(b"dan").unwrap()
        );
        let surfaces = assets
            .board_surfaces(0, view.board_row, view.board_scroll, None, None)
            .unwrap();
        assert!(surfaces.iter().any(|surface| !surface.vertices.is_empty()));
        let executable = read("EXE");
        let image = openmt2001::pe::PeImage::parse(&executable).unwrap();
        for (address, color) in [
            (0x5362ac, ROW_TEXT_COLOR),
            (0x536294, openmt2001::frontend_list::SELECTED_COLOR),
        ] {
            assert_eq!(
                u32::from_le_bytes(image.at(address, 4).unwrap().try_into().unwrap()),
                color
            );
        }
        let mut resources = crate::ui_text::resources::UiTextResources::load(
            &executable,
            &installer,
            &language,
            &index,
            &archive,
        )
        .unwrap();
        resources
            .install_board(&executable, &installer, german)
            .unwrap();
        for id in 2242..localized.row_count() as u32 {
            assert_eq!(
                resources.fonts().language.row(id).unwrap(),
                localized.row(id).unwrap()
            );
        }
        let before = resources.fonts().language.bytes().to_vec();
        assert!(
            resources
                .install_board(
                    &executable,
                    &installer,
                    Name::parse(b"missing_board").unwrap()
                )
                .is_err()
        );
        assert_eq!(resources.fonts().language.bytes(), before);
        resources
            .install_board(&executable, &installer, Name::parse(b"usa").unwrap())
            .unwrap();
        let usa = Name::parse(b"usa").unwrap().language(&installer).unwrap();
        assert_eq!(
            resources.fonts().language.row(2242).unwrap(),
            usa.row(1).unwrap()
        );
    }
}
