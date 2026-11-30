use super::{Assets, PreparedScene, Renderer, Surface, report_text, ui};
impl Assets {
    /// Mode5 (0x409f60): localized resident fields in the ordinary main panel.
    /// Link targets retain their live category/building identities in Report.
    pub fn citizen_panel(
        &self,
        renderer: &Renderer,
        report: &openmt2001::citizen::Report,
        scroll: usize,
    ) -> Result<(PreparedScene, [f32; 4]), String> {
        let label = |id: u32| -> Result<Vec<u8>, String> {
            self.strings
                .get(id as usize)
                .cloned()
                .ok_or_else(|| format!("citizen language row {id} missing"))
        };
        let mut surfaces = self.property_background(self.text_palette[17]);
        let mut title = self.property_title_fonts.clone();
        let mut name = label(report.name[0])?;
        name.push(0);
        name.extend(label(report.name[1])?);
        ui::text_widget_style4(
            &mut title,
            &self.property_title_tab,
            &name,
            self.property_title_text_bounds,
            self.text_palette[0],
        )?;
        let mut rows = Vec::new();
        for (heading, value) in [
            (0x45f, report.age),
            (0x5b7, report.class),
            (0x465, Some(report.activity)),
        ] {
            rows.push((
                label(heading)?,
                value.map(label).transpose()?.unwrap_or_default(),
            ));
        }
        for (heading, link) in [(0x464, &report.home), (0x466, &report.workplace)] {
            if let Some(link) = link {
                let mut value = match link.business_kind {
                    Some(kind) => label(
                        *self
                            .citizen_business_labels
                            .get(kind as usize)
                            .ok_or("citizen business kind missing")?,
                    )?,
                    None => label(0x35e)?,
                };
                value.push(0);
                value.extend(
                    self.block_labels
                        .get(link.category_kind as usize)
                        .ok_or("citizen block name missing")?,
                );
                rows.push((label(heading)?, value));
            }
        }
        if let Some(amount) = report.home_amount {
            rows.push((label(0x4a3)?, self.money(amount)?));
        }
        if let Some(cash) = report.cash {
            rows.push((label(0x4a4)?, self.money(cash)?));
        }
        rows.push((label(0x49c)?, Vec::new()));
        for desire in &report.desires {
            rows.push((label(*desire)?, Vec::new()));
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
        for (heading, value) in rows.iter().skip(scroll) {
            if line + 2 > layout.visible_rows() {
                break;
            }
            line += report_text::paint_information_pair(
                &mut fonts,
                &self.tab,
                &layout,
                line,
                [heading, value],
                &self.text_palette,
            )?;
        }
        surfaces.extend(title);
        surfaces.extend(fonts);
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
            [0., 0., 196., 320.],
        ))
    }
}
