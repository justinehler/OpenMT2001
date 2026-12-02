use super::super::super::super::visual_construction::ImageRef;
use super::super::tests as fixture;
use super::*;
fn secondary() -> Secondary {
    let mut s = fixture::secondary();
    let model = s
        .builder
        .resources
        .models
        .get_mut(&PanelId::Frontend(1))
        .unwrap();
    model.parts[0].indices = vec![0, 1, 2];
    for frame in &mut model.frames {
        frame[0] = [0., -20., 3.];
        frame[1] = [320., -20., 3.];
        frame[2] = [0., -200., 3.];
    }
    s
}
fn resources() -> Resources<'static> {
    Resources {
        regions: ["MAIN"; values::SESSION_REGIONS],
        captions: [7; 8],
        action_captions: [7; 3],
        scroll: ScrollResources {
            metric: [8, 10],
            arrow_metric: [7, 9],
            previous: [ImageRef::Null; 4],
            next: [ImageRef::Invalid; 4],
        },
    }
}
fn ready() -> Secondary {
    let mut s = secondary();
    let mut f = fixture::fonts();
    s.construct_resume(&mut f, &fixture::actions()).unwrap();
    s.construct_session_browser(&mut f, &resources()).unwrap();
    s
}
#[derive(Default)]
struct Host {
    events: Vec<&'static str>,
    tick: u32,
    fail_cancel: bool,
}
impl super::Host for Host {
    fn clear_first_global(&mut self) -> Result<(), String> {
        self.events.push("first");
        Ok(())
    }
    fn reset_players(&mut self) -> Result<(), String> {
        self.events.push("players");
        Ok(())
    }
    fn clear_second_global(&mut self) -> Result<(), String> {
        self.events.push("second");
        Ok(())
    }
    fn clear_nodes(&mut self) -> Result<(), String> {
        self.events.push("clear nodes");
        Ok(())
    }
    fn set_version(&mut self, v: [u32; 2]) -> Result<(), String> {
        assert_eq!(v, values::SESSION_NETWORK_VERSION);
        self.events.push("version");
        Ok(())
    }
    fn create_network(&mut self) -> Result<(), String> {
        self.events.push("create");
        Ok(())
    }
    fn install_callbacks(&mut self) -> Result<(), String> {
        self.events.push("callbacks");
        Ok(())
    }
    fn prepare_session(&mut self) -> Result<(), String> {
        self.events.push("prepare");
        Ok(())
    }
    fn rebuild(
        &mut self,
        f: &mut Fonts,
        rows: &mut RowGroup,
        details: &mut OrdinaryList,
        _row_scroll: &mut Scroll,
        detail_scroll: &mut Scroll,
        labels: &mut [RetainedText; values::SESSION_TEXTS],
        _saved: i32,
        copied_count: &mut Option<i32>,
    ) -> Result<(), String> {
        self.events.push("rebuild");
        *copied_count = Some(2);
        rows.set_capacity(f, 2)?;
        rows.append(f, 0, b"Quartz")?;
        rows.set_marker(0, 17);
        details.clear_with_scroll(f, Some(detail_scroll))?;
        labels[7].clear()?;
        Ok(())
    }
    fn preview(
        &mut self,
        _f: &mut Fonts,
        _rows: &mut RowGroup,
        _details: &mut OrdinaryList,
        _row_scroll: &mut Scroll,
        _detail_scroll: &mut Scroll,
        _labels: &mut [RetainedText; values::SESSION_TEXTS],
        _saved: i32,
    ) -> Result<(), String> {
        self.events.push("preview");
        Ok(())
    }
    fn begin_enumeration(&mut self) -> Result<(), String> {
        self.events.push("begin");
        Ok(())
    }
    fn cancel_enumeration(&mut self) -> Result<(), String> {
        self.events.push("cancel");
        if self.fail_cancel {
            Err("authored cancel refusal".into())
        } else {
            Ok(())
        }
    }
    fn reset_pending(&mut self) -> Result<(), String> {
        self.events.push("pending");
        Ok(())
    }
    fn present(&mut self, p: PanelId) -> Result<(), String> {
        assert!(matches!(p, PanelId::Frontend(2) | PanelId::Frontend(4)));
        self.events.push("present");
        Ok(())
    }
    fn select_session(
        &mut self,
        _f: &mut Fonts,
        selection: i32,
        _rows: &mut RowGroup,
        join: &mut Action,
        _labels: &mut [RetainedText; values::SESSION_TEXTS],
        _details: &mut OrdinaryList,
        _row_scroll: &mut Scroll,
        _detail_scroll: &mut Scroll,
    ) -> Result<(), String> {
        assert_eq!(selection, 17);
        self.events.push("select");
        join.set_disabled(false);
        Ok(())
    }
    fn clear_source_marker(&mut self) -> Result<(), String> {
        self.events.push("source marker");
        Ok(())
    }
    fn join_session(
        &mut self,
        _fonts: &mut Fonts,
        selection: i32,
        _row: i32,
        _rows: &mut RowGroup,
        join: &mut Action,
        active: &mut u8,
        _labels: &mut [RetainedText; values::SESSION_TEXTS],
        _details: &mut OrdinaryList,
        _row_scroll: &mut Scroll,
        _detail_scroll: &mut Scroll,
    ) -> Result<(), String> {
        assert_eq!(selection, 17);
        self.events.push("join");
        join.set_disabled(true);
        *active = 1;
        Ok(())
    }
    fn next_refresh(&mut self) -> Result<u32, String> {
        self.events.push("tick");
        self.tick += 1;
        Ok(self.tick)
    }
    fn reset_refresh(&mut self) -> Result<(), String> {
        self.events.push("reset tick");
        self.tick = 0;
        Ok(())
    }
}
#[test]
fn browser_retains_embedded_texts_and_distinct_allocated_controls_at_slot_one() {
    let mut s = secondary();
    assert!(
        s.construct_session_browser(&mut fixture::fonts(), &resources())
            .is_err()
    );
    assert!(s.session_browser().is_none());
    s.construct_resume(&mut fixture::fonts(), &fixture::actions())
        .unwrap();
    s.construct_session_browser(&mut fixture::fonts(), &resources())
        .unwrap();
    let p = s.session_browser().unwrap();
    assert_eq!(p.owner.panel.children.len(), 7);
    assert_eq!(p.owner.panel.group, Group::Secondary);
    assert_eq!(p.embedded.len(), values::SESSION_TEXTS);
    assert!(p.embedded[0].text.visible > 1);
    for target in values::SESSION_EARLY_COLOR_TEXTS
        .into_iter()
        .chain([values::SESSION_LATE_COLOR_TEXT])
    {
        let text = &p.embedded[target].text;
        assert_eq!(text.padding, 0);
        assert_eq!(text.line_mode, 1);
        assert!(
            text.colors[..text.group.count as usize]
                .iter()
                .all(|&c| c == values::SESSION_CAPTION_COLOR)
        );
    }

    for (i, label) in p.embedded.iter().enumerate() {
        assert_eq!(
            label.text.group.count,
            u32::from(
                i < values::SESSION_TEXT_REGIONS.len() && !values::SESSION_EMPTY_TEXTS.contains(&i)
            )
        );
    }
    assert_eq!(
        p.rows.as_ref().unwrap().capacity,
        values::SESSION_INITIAL_ROWS
    );
    let rows = p.rows.as_ref().unwrap();
    let scroll = p.row_scroll.as_ref().unwrap();
    assert_eq!(rows.indicator, Some(scroll.id));
    assert_eq!(scroll.attached, None);
    assert_eq!(scroll.extent, 0.);
    let details = p.details.as_ref().unwrap();
    let scroll = p.detail_scroll.as_ref().unwrap();
    assert_eq!(details.indicator, Some(scroll.id));
    assert_eq!(scroll.attached, Some(details.id));
    assert_eq!(s.group.links.head, Some(PanelId::Frontend(1)));
    assert_eq!(s.group.links.tail, Some(PanelId::Frontend(0)));
    assert!(
        s.construct_session_browser(&mut fixture::fonts(), &resources())
            .is_err()
    );
    assert!(s.require_complete().is_err());
}
#[test]
fn browser_show_events_hide_reset_keep_the_same_children() {
    let mut s = ready();
    let mut f = fixture::fonts();
    let mut h = Host::default();
    let row_id = &**s.session_browser().unwrap().rows.as_ref().unwrap() as *const RowGroup;
    let label_id = &s.session_browser().unwrap().embedded[0].text as *const Text;
    s.show_session_browser(&mut f, &mut h, true).unwrap();
    assert_eq!(
        h.events,
        [
            "first",
            "players",
            "second",
            "clear nodes",
            "version",
            "create",
            "callbacks",
            "prepare",
            "rebuild",
            "begin"
        ]
    );
    s.show_session_browser(&mut f, &mut h, false).unwrap();
    assert_eq!(h.events.len(), 10);
    s.session_browser_event(&mut f, &mut h, 29, 0, 0).unwrap();
    assert_eq!(s.session_browser().unwrap().saved_selection, Some(17));
    s.session_browser_event(&mut f, &mut h, 12, 1, 0).unwrap();
    assert_eq!(s.session_browser().unwrap().active, Some(1));
    h.tick = values::SESSION_REFRESH_LIMIT - 1;
    s.session_browser_event(&mut f, &mut h, 11, 0, 0).unwrap();
    assert_eq!(
        &h.events[h.events.len() - 5..],
        ["tick", "rebuild", "preview", "clear nodes", "reset tick"]
    );
    s.group.selected = Some(s.session_browser().unwrap().owner.panel.children[0]);
    s.reset_session_browser().unwrap();
    s.hide_session_browser(&mut h).unwrap();
    assert!(s.group.selected.is_none());
    assert_eq!(
        row_id,
        &**s.session_browser().unwrap().rows.as_ref().unwrap() as *const RowGroup
    );
    assert_eq!(
        label_id,
        &s.session_browser().unwrap().embedded[0].text as *const Text
    );
    assert_eq!(s.session_browser().unwrap().embedded[0].text.group.count, 1);
}
#[test]
fn browser_failed_layout_and_hide_keep_reached_owners_and_close_replay() {
    let mut s = secondary();
    let mut f = fixture::fonts();
    s.construct_resume(&mut f, &fixture::actions()).unwrap();
    let mut r = resources();
    r.captions[2] = u32::MAX;
    assert!(s.construct_session_browser(&mut f, &r).is_err());
    assert!(s.failed());
    assert_eq!(s.group.links.len(), 1);
    assert!(s.session_browser().unwrap().rows.is_none());
    assert_eq!(s.session_browser().unwrap().embedded[0].text.group.count, 1);
    assert!(s.construct_session_browser(&mut f, &resources()).is_err());
    let mut s = ready();
    let mut h = Host::default();
    s.show_session_browser(&mut f, &mut h, false).unwrap();
    let selection = s.session_browser().unwrap().owner.panel.children[0];
    s.group.selected = Some(selection);
    h.fail_cancel = true;
    assert!(s.hide_session_browser(&mut h).is_err());
    assert!(s.failed());
    assert_eq!(s.group.selected, Some(selection));
    assert_eq!(s.session_browser().unwrap().owner.panel.moving, 1);
    assert_eq!(s.session_browser().unwrap().owner.panel.requested, 0);
    assert!(s.hide_session_browser(&mut h).is_err());
}

#[test]
fn browser_color_stores_wait_for_their_actual_source_boundary() {
    let mut s = secondary();
    let mut f = fixture::fonts();
    s.construct_resume(&mut f, &fixture::actions()).unwrap();
    let mut r = resources();
    r.captions[5] = u32::MAX;
    assert!(s.construct_session_browser(&mut f, &r).is_err());
    let p = s.session_browser().unwrap();
    let text = &p.embedded[values::SESSION_EARLY_COLOR_TEXTS[0]].text;
    assert_eq!(text.group.count, 1);
    assert!(
        text.colors[..text.group.count as usize]
            .iter()
            .all(|&c| c == 0)
    );
    assert!(s.failed());
    assert_eq!(s.group.links.len(), 1);
}
