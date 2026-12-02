use super::{Assets, PreparedScene, Renderer, Surface, report_text, ui};
#[derive(Clone, Debug, PartialEq)]
pub struct CitizenTarget {
    pub bounds: [f32; 4],
    pub link: openmt2001::citizen::Link,
}
impl CitizenTarget {
    pub fn contains(&self, [x, y]: [f32; 2]) -> bool {
        let [l, t, r, b] = self.bounds;
        x >= l && x < r && y >= t && y < b
    }
}
type CitizenSurfaces = (Vec<Surface>, [f32; 4], Vec<CitizenTarget>);

impl Assets {
    /// Mode5 (0x409f60): localized resident fields in the ordinary main panel.
    /// Link targets retain their live category/building identities in Report.
    pub fn citizen_panel(
        &self,
        renderer: &Renderer,
        report: &openmt2001::citizen::Report,
        scroll: usize,
    ) -> Result<(PreparedScene, [f32; 4], Vec<CitizenTarget>), String> {
        let (surfaces, bounds, targets) = self.citizen_surfaces(report, scroll)?;
        Ok((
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
            )?,
            bounds,
            targets,
        ))
    }
    fn citizen_surfaces(
        &self,
        report: &openmt2001::citizen::Report,
        scroll: usize,
    ) -> Result<CitizenSurfaces, String> {
        let label = |id: u32| -> Result<Vec<u8>, String> {
            self.strings
                .get(id as usize)
                .cloned()
                .ok_or_else(|| format!("citizen language row {id} missing"))
        };
        let mut surfaces = self.property_background(self.text_palette[17]);
        // The background's final surface is the mode-specific title image.
        *surfaces.last_mut().unwrap() = self.citizen_title_icon.clone();
        let mut title = Vec::new();
        for (line, id) in report.name.into_iter().enumerate() {
            let mut fonts = self.rights_fonts.clone();
            let mut bounds = self.property_title_text_bounds;
            bounds[1] += line as f32 * openmt2001::gameplay_values::panels::RESIDENT_NAME_LINE_STEP;
            bounds[3] = bounds[1] + openmt2001::gameplay_values::panels::RESIDENT_NAME_HEIGHT;
            ui::text_widget_style4(
                &mut fonts,
                &self.rights_tab,
                &label(id)?,
                bounds,
                self.text_palette[0],
            )?;
            title.extend(fonts);
        }
        let mut rows = Vec::new();
        for (heading, value) in [
            (0x45f, report.age),
            (0x5b7, report.class),
            (0x465, Some(report.activity)),
        ] {
            rows.push((
                label(heading)?,
                value.map(label).transpose()?.unwrap_or_default(),
                None,
                false,
            ));
        }
        for (heading, link) in [(0x464, &report.home), (0x466, &report.workplace)] {
            if let Some(link) = link {
                let value = match link.business_kind {
                    Some(kind) => label(
                        *self
                            .citizen_business_labels
                            .get(kind as usize)
                            .ok_or("citizen business kind missing")?,
                    )?,
                    None => label(0x35e)?,
                };
                let property = self
                    .block_labels
                    .get(link.category_kind as usize)
                    .ok_or("citizen block name missing")?
                    .clone();
                // 0x409f60 emits these as distinct rich-list additions.
                rows.push((label(heading)?, Vec::new(), None, true));
                rows.push((value, Vec::new(), None, true));
                rows.push((property, Vec::new(), Some(link.clone()), true));
            }
        }
        if let Some(amount) = report.home_amount {
            rows.push((label(0x4a3)?, self.money(amount)?, None, false));
        }
        rows.push((
            label(openmt2001::gameplay_values::panels::RESIDENT_MONETARY_HEADING)?,
            Vec::new(),
            None,
            false,
        ));
        if let Some(cash) = report.cash {
            rows.push((label(0x4a4)?, self.money(cash)?, None, false));
        }
        rows.push((label(0x49c)?, Vec::new(), None, false));
        for desire in &report.desires {
            rows.push((label(*desire)?, Vec::new(), None, false));
        }
        let layout = report_text::Layout {
            bounds: [
                self.bounds[0],
                self.bounds[1] + 20.,
                self.bounds[2] - 1.,
                self.bounds[3],
            ],
        };
        let mut fonts = self.fonts.clone();
        let mut line = 0;
        let mut targets = Vec::new();
        for (heading, value, link, separate) in rows.iter().skip(scroll) {
            if line + 2 > layout.visible_rows() {
                break;
            }
            let height = if *separate {
                let (offsets, wrapped) = openmt2001::prompt_queue::wrap_with_gap(
                    &self.tab,
                    heading,
                    (layout.bounds[2] - layout.bounds[0]).trunc() as i32,
                    -1,
                )?;
                let height = offsets.len().saturating_sub(1).max(1);
                if line + height > layout.visible_rows() {
                    break;
                }
                for (offset, range) in offsets.windows(2).enumerate() {
                    let text = &wrapped[range[0]..(range[1] - 1).min(wrapped.len())];
                    report_text::paint_information_pair(
                        &mut fonts,
                        &self.tab,
                        &layout,
                        line + offset,
                        [text, &[]],
                        &self.text_palette,
                    )?;
                }
                height
            } else {
                report_text::paint_information_pair(
                    &mut fonts,
                    &self.tab,
                    &layout,
                    line,
                    [heading, value],
                    &self.text_palette,
                )?
            };
            if let Some(link) = link {
                // 0x42f490 attaches navigation to the final physical row.
                let row = line + height - 1;
                let mut bounds = layout.line(row, false);
                bounds[0] = layout.bounds[0];
                bounds[2] = layout.bounds[2];
                bounds[3] = layout.heading(row)[3];
                targets.push(CitizenTarget {
                    bounds,
                    link: link.clone(),
                });
            }
            line += height;
        }
        surfaces.extend(title);
        surfaces.extend(fonts);
        Ok((surfaces, [0., 0., 196., 320.], targets))
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Assets {
    /// Paint invented report data through the same CPU layout as citizen_panel.
    pub fn citizen_link_input_targets(
        report: &openmt2001::citizen::Report,
        wrapped: bool,
    ) -> Result<Vec<CitizenTarget>, String> {
        let mut assets = Self::routing_test_fixture();
        assets.bounds = [30., 40., if wrapped { 95. } else { 230. }, 300.];
        assets.property_title_text_bounds = [40., 6., 180., 24.];
        assets.tab = ui::synthetic_text_font(4, 6);
        assets.fonts = vec![Surface::solid()];
        assets.rights_tab = ui::synthetic_text_font(3, 5);
        assets.rights_fonts = vec![Surface::solid()];
        let encoded = |text: &[u8]| text.iter().map(|b| b - 32).collect::<Vec<_>>();
        assets.strings = vec![encoded(b"Example"); 0x700];
        assets.block_labels[0] = encoded(b"Alpha Road");
        Ok(assets.citizen_surfaces(report, 0)?.2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resident_names_render_as_separate_font_zero_widgets() {
        let mut assets = crate::locator::people_entry_tests::synthetic_assets();
        assets.bounds = [30., 40., 190., 300.];
        assets.property_title_icon.pixels = vec![11, 22, 33, 255];
        assets.citizen_title_icon.pixels = vec![44, 55, 66, 255];
        assets.property_title_text_bounds = [40., 6., 180., 24.];
        assets.property_title_tab = ui::synthetic_text_font(6, 9);
        assets.property_title_fonts = vec![Surface::solid()];
        assets.property_title_fonts[0].pixels = vec![21, 31, 41, 255];
        assets.rights_tab = ui::synthetic_text_font(3, 5);
        assets.rights_fonts = vec![Surface::solid()];
        assets.rights_fonts[0].pixels = vec![71, 81, 91, 255];
        assets.tab = ui::synthetic_text_font(4, 6);
        assets.fonts = vec![Surface::solid()];
        assets.strings = vec![vec![]; 0x700];
        assets.strings[1] = b"ELM".iter().map(|b| b - 32).collect();
        assets.strings[2] = b"RIVER".iter().map(|b| b - 32).collect();
        let report = openmt2001::citizen::Report {
            name: [1, 2],
            age: None,
            class: None,
            activity: 3,
            home: None,
            workplace: None,
            home_amount: None,
            cash: None,
            desires: vec![],
        };
        let (surfaces, _, _) = assets.citizen_surfaces(&report, 0).unwrap();
        assert!(surfaces.iter().any(|s| s.pixels == [44, 55, 66, 255]));
        assert!(surfaces.iter().all(|s| s.pixels != [11, 22, 33, 255]));
        let names: Vec<_> = surfaces
            .iter()
            .filter(|s| s.pixels == [71, 81, 91, 255] && !s.vertices.is_empty())
            .collect();
        assert_eq!(names.len(), 2, "each name uses its own font0 text widget");
        assert_eq!(names[0].vertices.len(), 3 * 6);
        assert_eq!(names[1].vertices.len(), 5 * 6);
        let y = |s: &Surface| {
            s.vertices
                .iter()
                .map(|v| v[1])
                .fold(f32::INFINITY, f32::min)
        };
        assert_eq!(
            y(names[1]) - y(names[0]),
            openmt2001::gameplay_values::panels::RESIDENT_NAME_LINE_STEP
        );
        assert!(
            surfaces
                .iter()
                .all(|s| s.pixels != [21, 31, 41, 255] || s.vertices.is_empty())
        );
    }

    #[test]
    fn citizen_link_bounds_exclude_adjacent_rows() {
        let target = CitizenTarget {
            bounds: [2., 56., 190., 67.],
            link: openmt2001::citizen::Link {
                category: 2,
                building: 17,
                business_kind: None,
                category_kind: 0,
            },
        };
        assert!(target.contains([3., 57.]));
        assert!(target.contains([189., 66.]));
        for point in [[1., 56.], [2., 55.], [190., 60.], [20., 67.]] {
            assert!(!target.contains(point));
        }
    }
}

#[cfg(test)]
#[path = "citizen_monetary_tests.rs"]
mod monetary_tests;
