//! Session browser's source-owned descriptor, embedded text and seven controls.
//! Network and scenario peers are synchronous host obligations, never no-ops.
use super::super::frontend_controls::{OrdinaryList, RowGroup, Scroll, ScrollResources};
use super::typed_panel::RetainedText;
use super::*;

pub struct Resources<'a> {
    pub regions: [&'a str; values::SESSION_REGIONS],
    pub captions: [u32; 8],
    pub action_captions: [u32; 3],
    pub scroll: ScrollResources,
}
/// These methods operate on the caller's live network/scenario owners. The
/// borrowed UI products are this browser's exact retained objects. A refusal
/// leaves prior UI/network effects intact and closes the containing frontier.
pub trait Host {
    fn clear_first_global(&mut self) -> Result<(), String>;
    fn reset_players(&mut self) -> Result<(), String>;
    fn clear_second_global(&mut self) -> Result<(), String>;
    fn clear_nodes(&mut self) -> Result<(), String>;
    fn set_version(&mut self, version: [u32; 2]) -> Result<(), String>;
    fn create_network(&mut self) -> Result<(), String>;
    fn install_callbacks(&mut self) -> Result<(), String>;
    fn prepare_session(&mut self) -> Result<(), String>;
    fn rebuild(
        &mut self,
        fonts: &mut Fonts,
        rows: &mut RowGroup,
        details: &mut OrdinaryList,
        row_scroll: &mut Scroll,
        detail_scroll: &mut Scroll,
        labels: &mut [RetainedText; values::SESSION_TEXTS],
        saved_selection: i32,
        copied_count: &mut Option<i32>,
    ) -> Result<(), String>;
    fn preview(
        &mut self,
        fonts: &mut Fonts,
        rows: &mut RowGroup,
        details: &mut OrdinaryList,
        row_scroll: &mut Scroll,
        detail_scroll: &mut Scroll,
        labels: &mut [RetainedText; values::SESSION_TEXTS],
        saved_selection: i32,
    ) -> Result<(), String>;
    fn begin_enumeration(&mut self) -> Result<(), String>;
    fn cancel_enumeration(&mut self) -> Result<(), String>;
    fn reset_pending(&mut self) -> Result<(), String>;
    fn present(&mut self, panel: PanelId) -> Result<(), String>;
    fn select_session(
        &mut self,
        fonts: &mut Fonts,
        selection: i32,
        rows: &mut RowGroup,
        join: &mut Action,
        labels: &mut [RetainedText; values::SESSION_TEXTS],
        details: &mut OrdinaryList,
        row_scroll: &mut Scroll,
        detail_scroll: &mut Scroll,
    ) -> Result<(), String>;
    fn clear_source_marker(&mut self) -> Result<(), String>;
    fn join_session(
        &mut self,
        fonts: &mut Fonts,
        selection: i32,
        row: i32,
        rows: &mut RowGroup,
        join: &mut Action,
        active: &mut u8,
        labels: &mut [RetainedText; values::SESSION_TEXTS],
        details: &mut OrdinaryList,
        row_scroll: &mut Scroll,
        detail_scroll: &mut Scroll,
    ) -> Result<(), String>;
    fn next_refresh(&mut self) -> Result<u32, String>;
    fn reset_refresh(&mut self) -> Result<(), String>;
}
pub struct SessionBrowser {
    pub owner: PanelOwner,
    pub bounds: [[f32; 4]; values::SESSION_REGIONS],
    pub embedded: [RetainedText; values::SESSION_TEXTS],
    pub actions: Vec<Box<Action>>,
    pub rows: Option<Box<RowGroup>>,
    pub row_scroll: Option<Box<Scroll>>,
    pub details: Option<Box<OrdinaryList>>,
    pub detail_scroll: Option<Box<Scroll>>,
    pub copied_count: Option<i32>,
    pub cleared: Option<u8>,
    pub saved_selection: Option<i32>,
    pub active: Option<u8>,
    started: bool,
}
impl SessionBrowser {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(builder, PanelId::Frontend(1), values::SESSION_SPAN, None)?,
            bounds: [[0.; 4]; values::SESSION_REGIONS],
            embedded: std::array::from_fn(|_| RetainedText::new([0.; 4])),
            actions: Vec::new(),
            rows: None,
            row_scroll: None,
            details: None,
            detail_scroll: None,
            copied_count: None,
            cleared: None,
            saved_selection: None,
            active: None,
            started: false,
        })
    }
    pub fn layout(
        &mut self,
        builder: &mut Builder,
        fonts: &mut Fonts,
        resources: &Resources<'_>,
    ) -> Result<(), String> {
        if self.started {
            return Err("Session layout cannot replay".into());
        }
        self.started = true;
        for &region in &values::SESSION_REGION_WRITES {
            self.bounds[region] =
                typed_panel::named(builder, self.owner.id, resources.regions[region])?;
        }
        let mut caption = resources.captions.iter();
        for (index, (&region, &font)) in values::SESSION_TEXT_REGIONS
            .iter()
            .zip(&values::SESSION_TEXT_FONTS)
            .enumerate()
        {
            let label = &mut self.embedded[index];
            label.text.style440650(
                values::PANEL_CENTER_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            label.text.extent440900(self.bounds[region])?;
            label.text.set_font(fonts, font)?;
            label.clear()?;
            label.text.line_mode = 1;
            if values::SESSION_EMPTY_TEXTS.contains(&index) {
                label
                    .text
                    .literal441770_unaligned(fonts, b"", &mut label.x)?;
            } else {
                label.identifier(
                    fonts,
                    *caption.next().ok_or("Session caption resource absent")?,
                )?;
            }
            if values::SESSION_EARLY_COLOR_TEXTS.last() == Some(&index) {
                for target in values::SESSION_EARLY_COLOR_TEXTS {
                    let text = &mut self.embedded[target].text;
                    text.colors[..text.group.count as usize].fill(values::SESSION_CAPTION_COLOR);
                }
            } else if index == values::SESSION_LATE_COLOR_TEXT {
                let text = &mut self.embedded[index].text;
                text.colors[..text.group.count as usize].fill(values::SESSION_CAPTION_COLOR);
            }
        }
        for (key, &region) in values::SESSION_ACTION_REGIONS.iter().enumerate() {
            self.actions
                .push(Box::new(Action::new(values::SESSION_ACTION_RGB[key])));
            self.owner.child(key as u32);
            let action = self.actions.last_mut().unwrap();
            action.visual.initialize442600(self.bounds[region])?;
            action.visual.scalars.insert(0x13c, 3);
            action
                .visual
                .caption_identifier442960(fonts, resources.action_captions[key])?;
            action.visual.caption.extent440900(self.bounds[region])?;
            action
                .visual
                .caption
                .set_font(fonts, values::SESSION_ACTION_FONT)?;
            action.visual.caption.style440650(
                values::PANEL_CENTER_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
        }
        let width = resources.scroll.metric[0] as f32;
        let region = self.bounds[values::SESSION_LIST_REGIONS[0]];
        let mut rect = region;
        rect[2] -= width;
        let id = self.owner.child(self.owner.panel.children.len() as u32);
        self.rows = Some(Box::new(RowGroup::new(id, 0, rect)));
        let rows = self.rows.as_mut().unwrap();
        rows.initialize(fonts)?;
        rows.set_capacity(fonts, values::SESSION_INITIAL_ROWS)?;
        let id = self.owner.child(self.owner.panel.children.len() as u32);
        self.row_scroll = Some(Box::new(Scroll::new(id, 0, true)));
        let scroll = self.row_scroll.as_mut().unwrap();
        scroll.initialize(
            super::super::super::case_zero_text::trunc(f64::from(rect[2]))?,
            super::super::super::case_zero_text::trunc(f64::from(region[1]))?,
            super::super::super::case_zero_text::trunc(
                f64::from(region[3]) - f64::from(region[1]),
            )?,
            &resources.scroll,
        )?;
        rows.attach(scroll)?;
        let region = self.bounds[values::SESSION_LIST_REGIONS[1]];
        let mut rect = region;
        rect[2] -= width;
        let id = self.owner.child(self.owner.panel.children.len() as u32);
        self.details = Some(Box::new(OrdinaryList::new(id, 0, rect)));
        let details = self.details.as_mut().unwrap();
        details.initialize(fonts)?;
        let list = details.product.as_mut().unwrap();
        list.primary.style440650(
            values::SESSION_DETAIL_STYLES[0],
            values::SESSION_DETAIL_OFFSETS[0],
            values::SESSION_DETAIL_OFFSETS[1],
        );
        list.secondary.style440650(
            values::SESSION_DETAIL_STYLES[1],
            values::SESSION_DETAIL_OFFSETS[0],
            values::SESSION_DETAIL_OFFSETS[1],
        );
        list.primary.gap = values::FRONTEND_ROW_GAP;
        list.secondary.gap = values::FRONTEND_ROW_GAP;
        list.primary.set_font(fonts, values::SESSION_DETAIL_FONT)?;
        list.secondary
            .set_font(fonts, values::SESSION_DETAIL_FONT)?;
        let id = self.owner.child(self.owner.panel.children.len() as u32);
        self.detail_scroll = Some(Box::new(Scroll::new(id, 1, true)));
        let scroll = self.detail_scroll.as_mut().unwrap();
        scroll.initialize(
            super::super::super::case_zero_text::trunc(f64::from(rect[2]))?,
            super::super::super::case_zero_text::trunc(f64::from(region[1]))?,
            super::super::super::case_zero_text::trunc(
                f64::from(region[3]) - f64::from(region[1]),
            )?,
            &resources.scroll,
        )?;
        details.indicator = Some(scroll.id);
        scroll.attach(details.id)?;
        self.copied_count = Some(0);
        self.cleared = Some(0);
        self.owner.finish_layout(builder)
    }
    fn clear_details(&mut self, fonts: &mut Fonts) -> Result<(), String> {
        self.details
            .as_mut()
            .ok_or("Session details absent")?
            .clear_with_scroll(fonts, self.detail_scroll.as_deref_mut())?;
        for &index in &values::SESSION_EMPTY_TEXTS {
            self.embedded[index].clear()?;
        }
        Ok(())
    }
    pub fn show(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        no_host: bool,
    ) -> Result<(), String> {
        if self.owner.begin_show()? {
            host.clear_first_global()?;
            host.reset_players()?;
            host.clear_second_global()?;
            self.active = Some(0);
            self.clear_details(fonts)?;
            host.clear_nodes()?;
            self.saved_selection = Some(-1);
            host.set_version(values::SESSION_NETWORK_VERSION)?;
            host.create_network()?;
            host.install_callbacks()?;
            host.prepare_session()?;
            host.rebuild(
                fonts,
                self.rows.as_mut().unwrap(),
                self.details.as_mut().unwrap(),
                self.row_scroll.as_mut().unwrap(),
                self.detail_scroll.as_mut().unwrap(),
                &mut self.embedded,
                -1,
                &mut self.copied_count,
            )?;
            host.begin_enumeration()?;
            self.actions[1].set_disabled(true);
            if no_host {
                self.actions[2].set_disabled(true);
            }
            self.owner.finish_show();
        }
        Ok(())
    }
    pub fn hide(&mut self, host: &mut impl Host, group: &mut PointerGroup) -> Result<(), String> {
        if self.owner.begin_hide()? {
            host.cancel_enumeration()?;
            self.owner.finish_hide(group);
        }
        Ok(())
    }
    /// Source clear-selection slot is RET; refresh is performed by show.
    pub fn reset(&mut self) -> Result<(), String> {
        self.owner.require_registered()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    pub fn event(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        group: &mut PointerGroup,
        code: u32,
        key: u32,
        row: i32,
    ) -> Result<(), String> {
        self.owner.require_registered()?;
        match code {
            29 if key == 0 => {
                let selected = self.rows.as_ref().unwrap().marker(row);
                self.saved_selection = Some(selected);
                host.select_session(
                    fonts,
                    selected,
                    self.rows.as_mut().unwrap(),
                    &mut self.actions[1],
                    &mut self.embedded,
                    self.details.as_mut().unwrap(),
                    self.row_scroll.as_mut().unwrap(),
                    self.detail_scroll.as_mut().unwrap(),
                )?;
            }
            12 => match key {
                2 => {
                    host.cancel_enumeration()?;
                    self.hide(host, group)?;
                    host.present(PanelId::Frontend(2))?;
                }
                0 => {
                    host.cancel_enumeration()?;
                    host.reset_pending()?;
                    self.hide(host, group)?;
                    host.present(PanelId::Frontend(4))?;
                }
                1 => {
                    host.clear_source_marker()?;
                    let saved = self
                        .saved_selection
                        .ok_or("Session selection has no first writer")?;
                    if saved <= -1 {
                        return Ok(());
                    }
                    self.saved_selection = Some(self.rows.as_ref().unwrap().marker(row));
                    host.join_session(
                        fonts,
                        self.saved_selection.unwrap(),
                        row,
                        self.rows.as_mut().unwrap(),
                        &mut self.actions[1],
                        self.active
                            .as_mut()
                            .ok_or("Session active first writer absent")?,
                        &mut self.embedded,
                        self.details.as_mut().unwrap(),
                        self.row_scroll.as_mut().unwrap(),
                        self.detail_scroll.as_mut().unwrap(),
                    )?;
                }
                _ => {}
            },
            11 => {
                let refresh = host.next_refresh()?;
                let saved = self.saved_selection.ok_or("Session refresh before show")?;
                host.rebuild(
                    fonts,
                    self.rows.as_mut().unwrap(),
                    self.details.as_mut().unwrap(),
                    self.row_scroll.as_mut().unwrap(),
                    self.detail_scroll.as_mut().unwrap(),
                    &mut self.embedded,
                    saved,
                    &mut self.copied_count,
                )?;
                host.preview(
                    fonts,
                    self.rows.as_mut().unwrap(),
                    self.details.as_mut().unwrap(),
                    self.row_scroll.as_mut().unwrap(),
                    self.detail_scroll.as_mut().unwrap(),
                    &mut self.embedded,
                    saved,
                )?;
                if refresh >= values::SESSION_REFRESH_LIMIT {
                    host.clear_nodes()?;
                    host.reset_refresh()?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}
impl Secondary {
    pub fn session_browser(&self) -> Option<&SessionBrowser> {
        self.session_browser.as_ref()
    }
    pub fn construct_session_browser(
        &mut self,
        fonts: &mut Fonts,
        resources: &Resources<'_>,
    ) -> Result<(), String> {
        self.admit(1)?;
        let result = (|| {
            self.session_browser = Some(SessionBrowser::begin(&mut self.builder)?);
            let browser = self.session_browser.as_mut().unwrap();
            browser.layout(&mut self.builder, fonts, resources)?;
            Self::register(&mut self.group, &mut browser.owner)
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn show_session_browser(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        no_host: bool,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .session_browser
            .as_mut()
            .ok_or("Session browser absent")?
            .show(fonts, host, no_host);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_session_browser(&mut self, host: &mut impl Host) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .session_browser
            .as_mut()
            .ok_or("Session browser absent")?
            .hide(host, &mut self.group);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn reset_session_browser(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        self.session_browser
            .as_mut()
            .ok_or("Session browser absent")?
            .reset()
    }
    pub fn session_browser_event(
        &mut self,
        fonts: &mut Fonts,
        host: &mut impl Host,
        code: u32,
        key: u32,
        row: i32,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary has failed".into());
        }
        let result = self
            .session_browser
            .as_mut()
            .ok_or("Session browser absent")?
            .event(fonts, host, &mut self.group, code, key, row);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}

#[cfg(test)]
#[path = "session_browser_construction_tests.rs"]
mod tests;
