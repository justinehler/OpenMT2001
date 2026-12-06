//! Auction block sketch (415220) and navigator map (4159a0).
use super::*;
use openmt2001::auction_panel::{BuildingCaption, Footprint, Maps};

impl Assets {
    pub fn map_bounds(&self) -> Result<[f32; 4], String> {
        self.map
            .regions
            .iter()
            .find(|r| r.name == "AUCTION_MAP_AREA")
            .map(|r| r.bounds)
            .ok_or_else(|| "Missing auction map area".into())
    }

    /// What 415220 leaves on the shared caption this frame: `Some(caption)` for
    /// the last building of the lot's chain under the pointer (640x480 space),
    /// whose caption is `None` when it has no linked business (empty text).
    /// Gated like the panel's draw: shown with its info, panel admitted, and
    /// 4342c0's input block clear. The original's hit test has no modal check.
    pub fn hovered_layout_building<'a>(
        &self,
        auction: Option<&'a openmt2001::auction_panel::Auction>,
        admitted: bool,
        blocked: bool,
        pointer: Option<[i32; 2]>,
    ) -> Result<Option<Option<&'a BuildingCaption>>, String> {
        let Some(pointer) = pointer else {
            return Ok(None);
        };
        let Some(maps) = auction
            .filter(|a| admitted && !blocked && a.visible && a.info.is_some())
            .and_then(|a| a.maps.as_ref())
        else {
            return Ok(None);
        };
        let layout = self
            .layout
            .regions
            .iter()
            .find(|r| r.name == "AUCTION_LAYOUT_AREA")
            .map(|r| r.bounds)
            .ok_or("Missing auction region AUCTION_LAYOUT_AREA")?;
        Ok(hovered_building(layout, &maps.buildings, pointer)
            .map(|index| maps.buildings[index].caption.as_ref()))
    }

    pub(super) fn bid_title(&self, surfaces: &mut Vec<Surface>, id: usize) -> Result<(), String> {
        let mut pages = self.fonts[0].clone();
        ui::text_widget_style3(
            &mut pages,
            &self.tabs[0],
            &self.strings[id],
            self.bid.title,
            u32::MAX,
        )?;
        surfaces.extend(pages);
        Ok(())
    }

    pub(super) fn map_surfaces(
        &self,
        surfaces: &mut Vec<Surface>,
        info: Option<&Info>,
        maps: Option<&Maps>,
    ) -> Result<(), String> {
        for (panel, title) in [(&self.layout, 1559), (&self.map, 1560)] {
            surfaces.extend(panel.base.iter().cloned());
            surfaces.push(panel.fill.clone());
            let mut pages = self.fonts[0].clone();
            ui::text_widget_style4(
                &mut pages,
                &self.tabs[0],
                &self.strings[title],
                panel.title,
                u32::MAX,
            )?;
            surfaces.extend(pages);
        }
        let Some(info) = info else {
            return Ok(());
        };
        let area = |panel: &Panel, name: &str| {
            panel
                .regions
                .iter()
                .find(|r| r.name == name)
                .map(|r| r.bounds)
                .ok_or_else(|| format!("Missing auction region {name}"))
        };
        let layout = area(&self.layout, "AUCTION_LAYOUT_AREA")?;
        let empty = Maps::default();
        let maps = maps.unwrap_or(&empty);
        let mut sketch = Surface::solid();
        for (rect, color) in sketch_rectangles(
            layout,
            info.category_color,
            &maps.buildings,
            &self.character_colors,
        )? {
            sketch.rect(rect, [color; 4]);
        }
        surfaces.push(sketch);
        let bounds = area(&self.map, "AUCTION_MAP_AREA")?;
        let origin = [(bounds[0] + bounds[2]) * 0.5, (bounds[1] + bounds[3]) * 0.5];
        let mut map = self.map_texture.clone();
        for block in maps.blocks.iter().filter(|b| b.flags & 1 == 0) {
            let [l, t, r, b] =
                openmt2001::navigator_map::rectangle(origin, block.center, block.size);
            let color = if block.category == 19 {
                0
            } else {
                block.color | 0xff000000
            };
            map.quad(
                [[l, t], [l, b], [r, b], [r, t]],
                [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                [color; 4],
            );
        }
        surfaces.push(map);
        let mut ownership = self.ownership_texture.clone();
        for block in &maps.blocks {
            if let Some(owner) = &block.owner {
                let color = *self
                    .character_colors
                    .get(owner.character as usize)
                    .ok_or("Auction map owner character outside palette")?;
                let color = openmt2001::navigator_map::ownership_colour(
                    block.category,
                    color,
                    owner.remaining,
                    owner.current,
                    maps.tick,
                );
                ownership.quad(
                    openmt2001::navigator_map::ownership_quad(origin, block.center, block.size)
                        .map(|p| [p[0], p[1]]),
                    [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                    [color; 4],
                );
            }
        }
        if !ownership.vertices.is_empty() {
            surfaces.push(ownership);
        }
        if let Some(block) = maps
            .blocks
            .iter()
            .find(|b| b.category == info.category as usize)
        {
            let mut highlight = Surface::solid();
            // 43d7d0 draws four two-pixel strips at 0.15 scale. Its alpha
            // pulses with the simulation tick; retain it through the map state.
            let color = !block.color | (maps.tick << 28);
            for rect in highlight_rectangles(origin, block.center, block.size) {
                highlight.rect(rect, [color; 4]);
            }
            surfaces.push(highlight);
        }
        Ok(())
    }
}

fn highlight_rectangles(origin: [f32; 2], center: [f32; 2], size: [f32; 2]) -> [[f32; 4]; 4] {
    let [w, h] = size.map(|v| f64::from(v) * f64::from(0.15f32));
    let l = (f64::from(center[0]) * f64::from(0.1f32) + f64::from(origin[0]) - w * 0.5) as f32;
    let t = (f64::from(center[1]) * f64::from(-0.1f32) + f64::from(origin[1]) - h * 0.5) as f32;
    let r = (f64::from(l) + w) as f32;
    let b = (f64::from(t) + h) as f32;
    [
        [l, t, l + 2., b],
        [r - 2., t, r, b],
        [l, t, r, t + 2.],
        [l, b - 2., r, b],
    ]
}

type ColoredRectangle = ([f32; 4], u32);
/// The frame rectangles of 415220 and the inner area its footprints fill.
fn sketch_frame(bounds: [f32; 4], color: u32) -> (Vec<ColoredRectangle>, [f32; 4]) {
    // 4152f8 insets each edge sequentially by 1/16, then draws a
    // property-coloured frame one eighth of the remaining width/height.
    let [mut l, mut t, mut r, mut b] = bounds.map(f64::from);
    l += (r - l) * 0.0625;
    r -= (r - l) * 0.0625;
    t += (b - t) * 0.0625;
    b -= (b - t) * 0.0625;
    let dx = (r - l) * 0.125;
    let dy = (b - t) * 0.125;
    let rgb = color & 0xffffff | 0xdf000000;
    let rectangles = vec![
        ([l as f32, t as f32, r as f32, (t + dy) as f32], rgb),
        ([l as f32, (b - dy) as f32, r as f32, b as f32], rgb),
        (
            [l as f32, (t + dy) as f32, (l + dx) as f32, (b - dy) as f32],
            rgb,
        ),
        (
            [(r - dx) as f32, (t + dy) as f32, r as f32, (b - dy) as f32],
            rgb,
        ),
    ];
    let inner = [
        (l + dx) as f32,
        (t + dy) as f32,
        (r - dx) as f32,
        (b - dy) as f32,
    ];
    (rectangles, inner)
}

/// One building's rectangle inside the frame; grid Y increases upward.
fn footprint_rectangle(inner: [f32; 4], footprint: &Footprint) -> [f32; 4] {
    let [l, t, r, b] = inner.map(f64::from);
    let w = f64::from((r - l) as f32);
    let h = f64::from((b - t) as f32);
    let [x0, z0, x1, z1] = footprint.grid.map(f64::from);
    let x = |n: f64| (l + w * 0.5 + (n - 3.5) * w / 7. * 0.9) as f32;
    let y = |n: f64| (t + h * 0.5 - (n - 3.5) * h / 7. * 0.9) as f32;
    [x(x0), y(z1 + 1.), x(x1 + 1.) - 1., y(z0) - 1.]
}

fn sketch_rectangles(
    bounds: [f32; 4],
    color: u32,
    buildings: &[Footprint],
    palette: &[u32],
) -> Result<Vec<ColoredRectangle>, String> {
    let (mut rectangles, inner) = sketch_frame(bounds, color);
    for footprint in buildings {
        let color = match footprint.character {
            Some(character) => {
                *palette
                    .get(character as usize)
                    .ok_or("Auction footprint character outside palette")?
                    & 0xffffff
                    | 0xdf000000
            }
            None => 0xdf7f7f7f,
        };
        rectangles.push((footprint_rectangle(inner, footprint), color));
    }
    Ok(rectangles)
}

/// 415220 asks the shared caption to show every building whose rectangle
/// contains the pointer (4342c0: strict X edges, inclusive Y), in chain order;
/// each show replaces the last, so the final containing building is the one
/// the caption keeps. The pointer is in 640x480 space.
pub(super) fn hovered_building(
    layout: [f32; 4],
    buildings: &[Footprint],
    pointer: [i32; 2],
) -> Option<usize> {
    let (_, inner) = sketch_frame(layout, 0);
    let [x, y] = pointer.map(|v| v as f32);
    buildings.iter().rposition(|footprint| {
        let [l, t, r, b] = footprint_rectangle(inner, footprint);
        x < r && x > l && y <= b && y >= t
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn auction_map_hover_presentation_consumes_ticks_and_rejects_stale_pointer_samples() {
        use openmt2001::auction_panel::map_hover::{Hover, Request};
        let mut view = super::View::default();
        let mut request = Request {
            bounds: [0., 0., 100., 100.],
            pointer: Some([50, 50]),
            blocked: false,
            modal: false,
            restricted: None,
        };
        let mut maps = openmt2001::auction_panel::Maps {
            blocks: vec![openmt2001::auction_panel::MapBlock {
                category: 7,
                flags: 0,
                center: [0.; 2],
                size: [100.; 2],
                color: 0,
                owner: None,
            }],
            ..Default::default()
        };
        view.update_map_hover(request, true, Some(&maps)).unwrap();
        assert_eq!(view.map_hover().category, Some(7));
        maps.blocks[0].flags = 1;
        view.update_map_hover(request, true, Some(&maps)).unwrap();
        assert_eq!(
            view.map_hover().category,
            Some(7),
            "idle presentation waits for activity"
        );
        view.map_activity.lock().unwrap().sample(&maps.blocks);
        view.update_map_hover(request, false, Some(&maps)).unwrap();
        assert_eq!(
            view.map_hover().category,
            Some(7),
            "hidden view does not consume refresh"
        );
        view.update_map_hover(request, true, Some(&maps)).unwrap();
        assert_eq!(
            view.map_hover(),
            Hover {
                category: None,
                reset_cursor: true
            }
        );
        view.map_activity.lock().unwrap().refresh = Some((
            request,
            Hover {
                category: Some(7),
                reset_cursor: true,
            },
        ));
        request.pointer = Some([80, 80]);
        view.update_map_hover(request, true, Some(&maps)).unwrap();
        assert_eq!(
            view.map_hover().category,
            None,
            "old pointer sample is discarded"
        );
        assert!(view.watch_map().is_some());
        assert!(view.watch_map().is_none());
    }

    use super::*;
    use openmt2001::auction_panel::{MapBlock, Maps};

    fn assets() -> Assets {
        let panel = |bounds: [f32; 4], title: [f32; 4], regions: &[(&str, [f32; 4])]| Panel {
            base: vec![],
            fill: Surface::solid(),
            title,
            backing: bounds,
            regions: regions
                .iter()
                .map(|(name, bounds)| openmt2001::ui_mesh::Region {
                    name: (*name).into(),
                    part: 0,
                    bounds: *bounds,
                })
                .collect(),
        };
        let mut tab = vec![0; 4 + 95 * 44];
        tab[..4].copy_from_slice(&95u32.to_le_bytes());
        for glyph in 0..95 {
            let at = 4 + glyph * 44;
            for uv in 0..8 {
                tab[at + uv * 4..at + uv * 4 + 4].copy_from_slice(&(glyph as f32).to_le_bytes());
            }
            tab[at + 32..at + 36].copy_from_slice(&5i32.to_le_bytes());
            tab[at + 36..at + 40].copy_from_slice(&6i32.to_le_bytes());
        }
        let encoded = |text: &str| text.bytes().map(|b| b - 32).collect::<Vec<_>>();
        let mut strings = vec![encoded("Caption"); 2245];
        strings[1549] = encoded("My Offer...");
        strings[1559] = encoded("Plot Diagram");
        strings[1560] = encoded("Wee Plan");
        strings[1563] = encoded("%s");
        strings[1564] = encoded("%s %s");
        strings[2243] = encoded("$");
        strings[2244] = vec![0x4c];
        Assets {
            bid: panel([150., 350., 490., 480.], [152., 352., 488., 370.], &[]),
            timer: panel([0.; 4], [0.; 4], &[]),
            top: panel(
                [200., 0., 440., 50.],
                [200., 0., 440., 18.],
                &[
                    ("AUCTION_TOP_BID_SHADING", [200., 20., 440., 50.]),
                    ("AUCTION_TOP_BID_INFO_LABEL", [230., 20., 440., 50.]),
                    ("AUCTION_TOP_BID_ICON", [200., 20., 230., 50.]),
                ],
            ),
            layout: panel(
                [0., 350., 110., 480.],
                [2., 352., 108., 370.],
                &[("AUCTION_LAYOUT_AREA", [5., 375., 105., 475.])],
            ),
            map: panel(
                [530., 350., 640., 480.],
                [532., 352., 638., 370.],
                &[("AUCTION_MAP_AREA", [535., 375., 635., 475.])],
            ),
            map_texture: Surface::solid(),
            ownership_texture: Surface::solid(),
            background: 0xbb000a28,
            category_titles: vec![0; 52],
            character_colors: vec![0xffdd2244; 10],
            portraits: (0..10).map(|_| Surface::solid()).collect(),
            participant_tokens: std::array::from_fn(|_| {
                (0..10).map(|_| Surface::solid()).collect()
            }),
            buttons: [
                [160., 390., 220., 420.],
                [230., 390., 290., 420.],
                [300., 390., 360., 420.],
                [370., 390., 420., 420.],
                [430., 390., 480., 420.],
            ],
            hidden_bid_toggle: [0.; 4],
            textures: std::array::from_fn(|_| std::array::from_fn(|_| Surface::solid())),
            toggle_indicators: [Surface::solid(), Surface::solid()],
            fonts: std::array::from_fn(|_| vec![Surface::solid(), Surface::solid()]),
            tabs: [tab.clone(), tab.clone()],
            label_font: vec![],
            label_tab: tab,
            text_colors: vec![u32::MAX; 18],
            strings,
            timer_labels: [vec![], vec![]],
        }
    }
    fn caption_origins(surfaces: &[Surface]) -> Vec<[f32; 2]> {
        surfaces
            .iter()
            .flat_map(|surface| surface.vertices.as_chunks::<6>().0.iter())
            .map(|glyph| {
                std::array::from_fn(|axis| {
                    glyph.iter().map(|v| v[axis]).fold(f32::INFINITY, f32::min)
                })
            })
            .collect()
    }

    #[test]
    fn auction_caption_rows_use_each_fonts_measured_line_height() {
        let mut assets = assets();
        let text = b"Ax By Cz".map(|b| b - 32);
        let bounds = [10.75, 20.75, 35.75, 91.75];
        for (font, height, first_y) in [(0, 17i32, 37.5), (1, 23, 31.5)] {
            // The line metric need not equal the visible glyph height.
            let at = 4 + usize::from(b'W' - 32) * 44 + 36;
            assets.tabs[font][at..at + 4].copy_from_slice(&height.to_le_bytes());
            let mut surfaces = vec![];
            assets
                .text_content(&mut surfaces, font, bounds, &text)
                .unwrap();
            assert_eq!(
                caption_origins(&surfaces),
                vec![
                    [12.5, first_y],
                    [16.5, first_y],
                    [20.5, first_y],
                    [24.5, first_y],
                    [28.5, first_y],
                    [18.5, 54.5],
                    [22.5, 54.5],
                ],
                "font {font}: measured line height, separate origin truncation, full-size glyphs"
            );
        }
    }

    #[test]
    fn auction_caption_wrap_uses_the_same_glyph_advances_as_drawing() {
        let mut assets = assets();
        let text = b"Ax By Cz".map(|b| b - 32);
        let bounds = [10.75, 20.75, 35.75, 91.75];
        let mut origins = vec![];
        for width in [5i32, 8] {
            let mut tab = ui::synthetic_text_font(width, 6);
            let at = 4 + usize::from(b'W' - 32) * 44 + 36;
            tab[at..at + 4].copy_from_slice(&17i32.to_le_bytes());
            assets.tabs[0] = tab;
            let mut surfaces = vec![];
            assets
                .text_content(&mut surfaces, 0, bounds, &text)
                .unwrap();
            origins.push(caption_origins(&surfaces));
        }
        // Five-unit glyphs advance four units: the first two words fit together.
        assert_eq!(origins[0].len(), 7);
        assert_eq!(origins[0][4], [28.5, 37.5]);
        assert_eq!(origins[0][5], [18.5, 54.5]);
        // Wider glyphs advance seven units and put each word on its own line.
        assert_eq!(
            origins[1],
            vec![
                [15.5, 29.5],
                [22.5, 29.5],
                [15.5, 46.5],
                [22.5, 46.5],
                [15.5, 63.5],
                [22.5, 63.5],
            ]
        );
    }

    #[test]
    fn auction_caption_timer_states_reach_the_measured_layout() {
        use crate::auction_controls::{State, TimerText};
        let mut assets = assets();
        let encoded = |text: &str| text.bytes().map(|b| b - 32).collect::<Vec<_>>();
        let bounds = [10.75, 20.75, 35.75, 91.75];
        assets.timer.title = bounds;
        assets.timer.regions.push(openmt2001::ui_mesh::Region {
            name: "AUCTION_TIMER_TIMER_AREA".into(),
            part: 0,
            bounds,
        });
        assets.strings[1561] = encoded("Ax By Cz");
        assets.strings[1562] = encoded("Ax %s Cz");
        assets.timer_labels = [encoded("Ax By Cz"), encoded("Ex Fy Gz")];
        for (tab, height) in assets.tabs.iter_mut().zip([17i32, 23]) {
            let at = 4 + usize::from(b'W' - 32) * 44 + 36;
            tab[at..at + 4].copy_from_slice(&height.to_le_bytes());
        }
        for timer_text in [
            TimerText::Seconds(31),
            TimerText::Label { no_sale: false },
            TimerText::Label { no_sale: true },
        ] {
            let state = State {
                ticks: 1,
                timer_visible: true,
                timer_text: Some(timer_text),
                ..Default::default()
            };
            let surfaces = assets
                .surfaces_with_info(
                    &state,
                    None,
                    false,
                    None,
                    None,
                    &[],
                    None,
                    Projection::default(),
                )
                .unwrap();
            // The live surface path appends the timer title's two font pages,
            // then the formatted countdown or either runtime-provided label.
            let timer = &surfaces[surfaces.len() - 4..];
            for (pages, first_y) in [(&timer[..2], 37.5), (&timer[2..], 31.5)] {
                let origins = caption_origins(pages);
                assert_eq!(origins.len(), 7);
                assert_eq!(origins[0], [12.5, first_y]);
                assert_eq!(origins[5], [18.5, 54.5]);
            }
        }
    }

    fn extent(surface: &Surface) -> [f32; 4] {
        surface.vertices.iter().fold(
            [
                f32::INFINITY,
                f32::INFINITY,
                f32::NEG_INFINITY,
                f32::NEG_INFINITY,
            ],
            |b, v| {
                [
                    b[0].min(v[0]),
                    b[1].min(v[1]),
                    b[2].max(v[0]),
                    b[3].max(v[1]),
                ]
            },
        )
    }
    fn active_bidder() -> crate::auction_controls::Bidder {
        crate::auction_controls::Bidder {
            current: 2,
            winner: u32::MAX,
            price: 1250,
            passed: 0,
            withdrawn: 0,
        }
    }

    fn assert_bid_panel(state: &crate::auction_controls::State, enabled: bool, caption: bool) {
        let assets = assets();
        let auction = openmt2001::auction_panel::Auction {
            visible: true,
            controls: state.clone(),
            ..Default::default()
        };
        // Isolate the bid panel from the separate turn-timer window.
        let mut bid = state.clone();
        bid.timer_visible = false;
        let surfaces = assets
            .surfaces_with_info(
                &bid,
                None,
                false,
                None,
                None,
                &[],
                None,
                Projection::new(
                    [1024., 768.],
                    crate::render_settings::FrameLayout::Stretch,
                    [1280, 960],
                ),
            )
            .unwrap();
        for (i, &[l, t, r, b]) in assets.buttons.iter().enumerate() {
            let drawn = surfaces.iter().any(|s| {
                let e = extent(s);
                !s.vertices.is_empty() && e[0] >= l && e[1] >= t && e[2] <= r && e[3] <= b
            });
            assert_eq!(drawn, enabled, "button {i} drawing");
            let point = Some([(l + r) * 0.5, (t + b) * 0.5]);
            let mut view = View::default();
            assert_eq!(
                view.tutorial_control_at(&assets, point, &auction),
                enabled.then_some([65, 66, 67, 70, 69][i]),
                "button {i} hover"
            );
            assert_eq!(view.mouse(&assets, &auction, point, true), None);
            assert_eq!(view.pointer_click_cue(&assets, &auction, point), enabled);
            assert_eq!(
                view.mouse(&assets, &auction, point, false),
                enabled.then_some(i as u32),
                "button {i} click"
            );
            // A held control cannot fire if the eligibility changes before release.
            let mut shown = auction.clone();
            shown.controls.buttons_enabled = 31;
            view.mouse(&assets, &shown, point, true);
            assert_eq!(
                view.mouse(&assets, &auction, point, false),
                enabled.then_some(i as u32)
            );
        }
        let mut title = Vec::new();
        assets.bid_title(&mut title, 1549).unwrap();
        let glyphs = title.iter().find(|s| !s.vertices.is_empty()).unwrap();
        assert_eq!(
            surfaces.iter().any(|s| s.vertices == glyphs.vertices),
            caption,
            "Your Bid caption follows the current bidder, independently of controls"
        );
    }

    #[test]
    fn bid_controls_draw_and_accept_input_only_for_eligible_current_participant() {
        use crate::auction_controls::{Bidder, State};
        let active = active_bidder();
        // 414b80..414b9d: current local player, not local winner, neither
        // passed nor withdrawn. There is no cash or separate finished gate.
        for (name, bidder, enabled, caption) in [
            ("current", active, true, true),
            (
                "other turn",
                Bidder {
                    current: 1,
                    ..active
                },
                false,
                false,
            ),
            (
                "passed",
                Bidder {
                    passed: 1,
                    ..active
                },
                false,
                true,
            ),
            (
                "pulled out",
                Bidder {
                    withdrawn: 1,
                    ..active
                },
                false,
                true,
            ),
            (
                "local winner",
                Bidder {
                    winner: 2,
                    ..active
                },
                false,
                true,
            ),
            (
                "other winner",
                Bidder {
                    current: 1,
                    winner: 1,
                    ..active
                },
                false,
                false,
            ),
            (
                "no current participant",
                Bidder {
                    current: u32::MAX,
                    ..active
                },
                false,
                false,
            ),
            (
                "other winner with local current",
                Bidder {
                    winner: 1,
                    ..active
                },
                true,
                true,
            ),
        ] {
            let mut state = State::default();
            state.tick(bidder, 2, 0, |_| Ok(None)).unwrap();
            assert_eq!(
                state.buttons_enabled,
                if enabled { 31 } else { 0 },
                "{name}"
            );
            assert_eq!(state.price_label, caption.then_some(1250), "{name}");
            assert_bid_panel(&state, enabled, caption);
        }
    }

    #[test]
    fn bid_panel_hides_after_pull_out_button_and_auto_pull_out_timer() {
        use crate::auction_controls::{Call, State, TickCall};
        let active = active_bidder();
        let withdrawn = crate::auction_controls::Bidder {
            current: 1,
            withdrawn: 1,
            ..active
        };
        let mut state = State::default();
        state.tick(active, 2, 0, |_| Ok(None)).unwrap();
        assert_bid_panel(&state, true, true);
        let mut actions = Vec::new();
        state
            .button(3, active.current, 2, active.price, |call| {
                if let Call::Action(command) = call {
                    actions.push(command);
                }
                Ok(true)
            })
            .unwrap();
        assert_eq!(actions.len(), 1);
        assert_eq!((actions[0].action, actions[0].participant), (2, 2));
        assert_bid_panel(&state, false, true); // caption clears on the next tick
        state.tick(withdrawn, 2, 0, |_| Ok(None)).unwrap();
        assert_bid_panel(&state, false, false);

        state.tick(active, 2, 0, |_| Ok(None)).unwrap();
        state.timer.remaining = 0;
        let mut withdrawals = 0;
        state
            .tick(active, 2, 0, |call| {
                if let TickCall::Withdraw(player) = call {
                    assert_eq!(player, 2);
                    withdrawals += 1;
                    return Ok(Some(withdrawn));
                }
                Ok(None)
            })
            .unwrap();
        assert_eq!(withdrawals, 1);
        assert_eq!(state.timer.remaining, 800);
        assert_bid_panel(&state, false, true); // original writes caption before withdrawing
        state.tick(withdrawn, 2, 0, |_| Ok(None)).unwrap();
        assert_bid_panel(&state, false, false);
    }

    #[test]
    fn unaffordable_bid_keeps_controls_visible_and_clickable() {
        use crate::auction_controls::{Call, State};
        let active = active_bidder();
        for button in 0..3 {
            let mut state = State::default();
            state.tick(active, 2, 0, |_| Ok(None)).unwrap();
            let mut checks = 0;
            state
                .button(button, active.current, 2, active.price, |call| {
                    match call {
                        Call::Affordable(_) => checks += 1,
                        Call::Action(_) => panic!("unaffordable bid dispatched"),
                        _ => {}
                    }
                    Ok(false)
                })
                .unwrap();
            assert_eq!(checks, 1);
            assert_bid_panel(&state, true, true);
        }
    }
    #[test]
    fn block_layout_hover_names_the_last_building_under_the_pointer() {
        let assets = assets();
        let caption = |name: &[u8], id| {
            Some(BuildingCaption {
                proprietor: Some(name.to_vec()),
                name_text_id: id,
            })
        };
        let maps = Maps {
            buildings: vec![
                Footprint {
                    grid: [0, 0, 2, 3],
                    character: Some(0),
                    caption: caption(b"Alpha", 1),
                },
                // Overlaps the first building's lower rows; chain order wins.
                Footprint {
                    grid: [1, 0, 3, 1],
                    character: None,
                    caption: caption(b"Beta", 2),
                },
                Footprint {
                    grid: [5, 5, 6, 6],
                    character: None,
                    caption: None,
                },
            ],
            ..Default::default()
        };
        let layout = [5., 375., 105., 475.];
        let (_, inner) = sketch_frame(layout, 0);
        let centre = |index: usize| {
            let [l, t, r, b] = footprint_rectangle(inner, &maps.buildings[index]);
            [((l + r) / 2.) as i32, ((t + b) / 2.) as i32]
        };
        let auction = openmt2001::auction_panel::Auction {
            visible: true,
            info: Some(Info {
                category: 7,
                category_color: 0xff22bb44,
                character: 0,
                actor: b"Player\0".to_vec(),
                price: 100,
            }),
            maps: Some(maps.clone()),
            ..Default::default()
        };
        let at = |point| {
            assets
                .hovered_layout_building(Some(&auction), true, false, Some(point))
                .unwrap()
        };
        // Near the top edge of the first building: only it contains the point.
        let upper = {
            let [l, t, r, _] = footprint_rectangle(inner, &maps.buildings[0]);
            [((l + r) / 2.) as i32, t as i32 + 2]
        };
        assert_eq!(at(upper), Some(maps.buildings[0].caption.as_ref()));
        // The overlap belongs to the later chain entry.
        let overlap = {
            let [_, _, r, b] = footprint_rectangle(inner, &maps.buildings[0]);
            let [l1, t1, _, _] = footprint_rectangle(inner, &maps.buildings[1]);
            [((l1 + r) / 2.) as i32, ((t1 + b) / 2.) as i32]
        };
        assert_eq!(at(overlap), Some(maps.buildings[1].caption.as_ref()));
        // A building without a linked business is hovered with an empty caption.
        assert_eq!(at(centre(2)), Some(None));
        // The frame and anything outside the layout hover nothing.
        assert_eq!(at([0, 0]), None);
        assert_eq!(at([105, 475]), None);
        assert_eq!(
            hovered_building(layout, &maps.buildings, centre(2)),
            Some(2)
        );
        // Gating: panel not admitted, input blocked (4342c0), no pointer, room
        // panel hidden or without its title info or maps. A modal prompt does
        // not gate it: the original's hit test never looks at one.
        let point = centre(0);
        assert!(
            assets
                .hovered_layout_building(Some(&auction), true, false, Some(point))
                .unwrap()
                .is_some()
        );
        for (auction, admitted, blocked, pointer) in [
            (Some(&auction), false, false, Some(point)),
            (Some(&auction), true, true, Some(point)),
            (Some(&auction), true, false, None),
            (None, true, false, Some(point)),
        ] {
            assert_eq!(
                assets
                    .hovered_layout_building(auction, admitted, blocked, pointer)
                    .unwrap(),
                None
            );
        }
        let mut hidden = auction.clone();
        hidden.visible = false;
        let mut untitled = auction.clone();
        untitled.info = None;
        let mut unmapped = auction.clone();
        unmapped.maps = None;
        for room in [&hidden, &untitled, &unmapped] {
            assert_eq!(
                assets
                    .hovered_layout_building(Some(room), true, false, Some(point))
                    .unwrap(),
                None
            );
        }
    }
    #[test]
    fn production_auction_hud_draws_both_maps_footprints_and_bid_labels() {
        let assets = assets();
        let info = Info {
            category: 7,
            category_color: 0xff22bb44,
            character: 0,
            actor: b"Player\0".to_vec(),
            price: 100,
        };
        let maps = Maps {
            blocks: vec![
                MapBlock {
                    category: 7,
                    flags: 0,
                    center: [0., 0.],
                    size: [80., 80.],
                    color: info.category_color,
                    owner: None,
                },
                MapBlock {
                    category: 19,
                    flags: 0,
                    center: [100., 0.],
                    size: [40., 40.],
                    color: u32::MAX,
                    owner: None,
                },
            ],
            buildings: vec![
                Footprint {
                    grid: [0, 0, 2, 3],
                    character: Some(0),
                    caption: None,
                },
                Footprint {
                    grid: [4, 4, 6, 6],
                    character: None,
                    caption: None,
                },
            ],
            tick: 15,
        };
        let mut surfaces = vec![];
        assets
            .map_surfaces(&mut surfaces, Some(&info), Some(&maps))
            .unwrap();
        // Two title bars precede a frame and the two live building footprints.
        let sketch = &surfaces[6];
        assert_eq!(sketch.vertices.len(), 6 * 6);
        assert_eq!(sketch.alpha, vec![0xdf; 36]);
        let colours = sketch
            .vertices
            .as_chunks::<6>()
            .0
            .iter()
            .map(|q| q[0][3..6].to_vec())
            .collect::<Vec<_>>();
        assert_eq!(colours[0], colours[3]);
        assert_ne!(colours[4], colours[5]);
        assert_eq!(colours[5], vec![127. / 255.; 3]);
        // The first footprint occupies the lower-left cells: Z increases up.
        assert!((25. ..26.).contains(&sketch.vertices[24][0]));
        assert!((420. ..422.).contains(&sketch.vertices[24][1]));
        assert!((49. ..51.).contains(&sketch.vertices[26][0]));
        assert!((453. ..455.).contains(&sketch.vertices[26][1]));
        let map = &surfaces[7];
        assert_eq!(map.vertices.len(), 12);
        assert_eq!(map.alpha, [vec![255; 6], vec![0; 6]].concat());
        assert_eq!(extent(&surfaces[8]), [579., 419., 591., 431.]);
        let state = crate::auction_controls::State {
            ticks: 1,
            price_label: Some(100),
            buttons_enabled: 31,
            ..Default::default()
        };
        let hud = assets
            .surfaces_with_info(
                &state,
                None,
                false,
                Some(&info),
                Some(&maps),
                &[],
                None,
                Projection::default(),
            )
            .unwrap();
        let title = hud
            .iter()
            .find(|s| s.vertices.len() == 11 * 6 && extent(s)[1] > 350.)
            .unwrap();
        assert_eq!(extent(title)[0], 153.5); // style3: left + 2, minus the half pixel
        for (i, amount) in ["$50", "$100", "$500"].iter().enumerate() {
            let [l, t, r, b] = assets.buttons[i];
            let text = hud
                .iter()
                .find(|s| {
                    if s.vertices.len() != amount.len() * 6 {
                        return false;
                    }
                    let e = extent(s);
                    e[0] >= l && e[1] >= t && e[2] <= r && e[3] <= b
                })
                .unwrap();
            assert_eq!(
                text.vertices
                    .as_chunks::<6>()
                    .0
                    .iter()
                    .map(|q| q[0][6] as u8)
                    .collect::<Vec<_>>(),
                amount.bytes().map(|b| b - 32).collect::<Vec<_>>()
            );
        }
        let mut owned = maps.clone();
        owned.blocks[0].owner = Some(openmt2001::auction_panel::MapOwner {
            character: 0,
            remaining: 48,
            current: false,
        });
        let mut markers = vec![];
        assets
            .map_surfaces(&mut markers, Some(&info), Some(&owned))
            .unwrap();
        assert_eq!(extent(&markers[8]), [582., 422., 588., 428.]);
        assert_eq!(markers[8].alpha, vec![255; 6]);
        assert_eq!(
            markers[8].vertices[0][3..6],
            [221. / 255., 34. / 255., 68. / 255.]
        );
        owned.blocks[0].owner.as_mut().unwrap().remaining = 24;
        let mut expired = vec![];
        assets
            .map_surfaces(&mut expired, Some(&info), Some(&owned))
            .unwrap();
        assert_eq!(expired[8].alpha, vec![0; 6]);
        // An empty utility still draws the coloured frame, with no footprints.
        let mut utility = maps;
        utility.buildings.clear();
        let mut empty = vec![];
        assets
            .map_surfaces(&mut empty, Some(&info), Some(&utility))
            .unwrap();
        assert_eq!(empty[6].vertices.len(), 24);
    }
}
