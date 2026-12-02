use super::super::tests::{input, panel_fonts, primary};
use super::*;
#[derive(Default)]
struct HostLog {
    calls: Vec<String>,
    fail_gap: Option<usize>,
    fail_restore: bool,
}
impl Host for HostLog {
    fn setup_gap_write(&mut self, record: usize, gap: i8) -> Result<(), String> {
        self.calls.push(format!("gap:{record}:{gap}"));
        if self.fail_gap == Some(record) {
            Err("invented storage failure".into())
        } else {
            Ok(())
        }
    }
    fn publish_buttons(&mut self, buttons: [WidgetId; 3]) -> Result<(), String> {
        assert_eq!(
            buttons.map(|b| b.kind),
            [
                WidgetKind::PrimaryChild(0),
                WidgetKind::PrimaryChild(1),
                WidgetKind::PrimaryChild(2)
            ]
        );
        self.calls.push("aliases".into());
        Ok(())
    }
    fn button_dimensions(&mut self) -> Result<[i32; 2], String> {
        self.calls.push("dimensions".into());
        Ok([19, 13])
    }
    fn disable_controls(&mut self) -> Result<(), String> {
        self.calls.push("disable".into());
        Ok(())
    }
    fn enable_control_tree(&mut self, key: u32) -> Result<(), String> {
        self.calls.push(format!("enable:{key}"));
        Ok(())
    }
    fn restore_controls(&mut self) -> Result<(), String> {
        self.calls.push("restore".into());
        if self.fail_restore {
            Err("invented restore failure".into())
        } else {
            Ok(())
        }
    }
    fn finish_auction_ui(&mut self) -> Result<(), String> {
        self.calls.push("auction".into());
        Ok(())
    }
    fn reply(&mut self, callback: u64, button: u32, context: u32) -> Result<(), String> {
        self.calls
            .push(format!("reply:{callback}:{button}:{context}"));
        Ok(())
    }
    fn dismiss_context(&mut self, context: u32) -> Result<(), String> {
        self.calls.push(format!("dismiss:{context}"));
        Ok(())
    }
}
fn text() -> InitialText<'static> {
    InitialText {
        title: b"Title",
        body: b"Body",
        button: b"Press",
    }
}
fn images() -> [ImageRef; 3] {
    [ImageRef::Null; 3]
}
/// Invented links exercise slot admission without claiming earlier layouts.
fn preceding() -> (Primary, Fonts) {
    let mut p = primary();
    let mut fonts = panel_fonts();
    p.construct_world(&input(), [0; 600], &mut fonts).unwrap();
    for e in &registration::PRIMARY[1..9] {
        p.group.as_mut().unwrap().links.register(e.id).unwrap();
    }
    (p, fonts)
}
#[test]
fn prompt_retains_four_records_reverse_children_and_tenth_slot() {
    use ConstructionEvent as E;
    let (mut p, mut fonts) = preceding();
    let mut host = HostLog::default();
    p.construct_prompt(&mut fonts, images(), text(), &mut host)
        .unwrap();
    let q = p.prompt().unwrap();
    assert_eq!(
        q.owner.descriptor,
        DescriptorIdentity::Archive(PanelId::OtherPrimary(9))
    );
    assert_eq!(
        q.owner.events,
        std::iter::once(E::Bound)
            .chain(values::PROMPT_BUTTON_KEYS.map(E::Child))
            .chain([E::LayoutReturned, E::Registered])
            .collect::<Vec<_>>()
    );
    for r in &q.records {
        assert_eq!(r.text_count, 2);
        assert!(!r.active);
        assert_eq!(r.button_count, 0);
        assert_eq!(
            r.labels[0].text.group.row(0).unwrap(),
            fonts.map(b"Title").unwrap()
        );
        assert_eq!(
            r.labels[1].text.group.row(0).unwrap(),
            fonts.map(b"Body").unwrap()
        );
        assert_eq!(
            r.labels[1].text.gap, 0,
            "setup writes beyond text[2], not body gap"
        );
    }
    assert_eq!(
        q.buttons.iter().map(|b| b.key).collect::<Vec<_>>(),
        values::PROMPT_BUTTON_KEYS
    );
    assert!(q.buttons.iter().all(|b| !b.visible));
    assert_eq!(q.portrait_body[0], q.portrait[2]);
    assert_eq!(host.calls.len(), 6);
    assert_eq!(&host.calls[4..], ["aliases", "dimensions"]);
    assert_eq!(p.group().unwrap().links.len(), 10);
    assert_eq!(
        p.group().unwrap().links.head,
        Some(PanelId::OtherPrimary(9))
    );
    assert_eq!(
        p.group()
            .unwrap()
            .links
            .next(PanelId::OtherPrimary(9))
            .unwrap(),
        Some(PanelId::OtherPrimary(8))
    );
    assert!(p.require_complete().is_err());
    assert!(
        p.construct_prompt(&mut fonts, images(), text(), &mut host)
            .is_err()
    );
}
#[test]
fn prompt_show_queue_event_hide_and_reset_keep_labels_and_buttons() {
    let (mut p, mut fonts) = preceding();
    let mut host = HostLog::default();
    p.construct_prompt(&mut fonts, images(), text(), &mut host)
        .unwrap();
    let q = p.prompt.as_mut().unwrap();
    let buttons = q
        .buttons
        .iter()
        .map(|b| &**b as *const _)
        .collect::<Vec<_>>();
    let text_bytes = q.records[0].labels[0].text.group.bytes.as_ptr();
    q.show(&mut fonts, true, &mut host).unwrap();
    assert_eq!(q.head, Some(0));
    assert_eq!(q.created, Some(0));
    assert_eq!(q.records[0].remaining, values::PROMPT_TIMEOUT);
    q.records[0].button_count = 1;
    q.records[0].button_titles[0] = 5;
    q.records[0].callback = Some(71);
    q.records[0].context = 23;
    q.layout_buttons(&mut fonts).unwrap();
    assert_eq!(q.buttons.iter().filter(|b| b.visible).count(), 1);
    q.show(&mut fonts, true, &mut host).unwrap(); // force-show appends a record
    assert_eq!(q.head, Some(0));
    assert_eq!(q.created, Some(1));
    assert_eq!(q.records[0].next, Some(1));
    q.event(
        12,
        0,
        [false; 2],
        [false; 2],
        p.group.as_mut().unwrap(),
        &mut fonts,
        true,
        &mut host,
    )
    .unwrap();
    assert_eq!(q.head, Some(1));
    assert!(!q.records[0].active);
    assert!(host.calls.contains(&"reply:71:0:23".into()));
    assert!(host.calls.contains(&"dismiss:23".into()));
    q.records[1].remaining = 0;
    q.event(
        1,
        0,
        [false; 2],
        [false; 2],
        p.group.as_mut().unwrap(),
        &mut fonts,
        true,
        &mut host,
    )
    .unwrap();
    assert_eq!(q.head, None);
    assert_eq!(q.owner.panel.requested, 0);
    q.reset().unwrap();
    assert_eq!(q.created, None);
    assert!(q.records.iter().all(|r| !r.active && r.next.is_none()));
    assert_eq!(
        buttons,
        q.buttons
            .iter()
            .map(|b| &**b as *const _)
            .collect::<Vec<_>>()
    );
    assert_eq!(text_bytes, q.records[0].labels[0].text.group.bytes.as_ptr());
}
#[test]
fn prompt_failures_keep_reached_records_and_forbid_replay() {
    let mut p = primary();
    let mut fonts = panel_fonts();
    let mut host = HostLog::default();
    assert!(
        p.construct_prompt(&mut fonts, images(), text(), &mut host)
            .is_err()
    );
    let (mut p, mut fonts) = preceding();
    host.fail_gap = Some(1);
    assert!(
        p.construct_prompt(&mut fonts, images(), text(), &mut host)
            .is_err()
    );
    assert_eq!(p.phase(), Phase::Failed);
    assert_eq!(p.group().unwrap().links.len(), 9);
    assert_eq!(p.prompt().unwrap().records[1].text_count, 2);
    assert_eq!(p.prompt().unwrap().records[2].text_count, 0);
    assert!(p.prompt().unwrap().buttons.is_empty());
    assert!(p.show_prompt(&mut fonts, true, &mut host).is_err());
    let (mut p, mut fonts) = preceding();
    let mut host = HostLog::default();
    p.construct_prompt(&mut fonts, images(), text(), &mut host)
        .unwrap();
    p.show_prompt(&mut fonts, true, &mut host).unwrap();
    p.group.as_mut().unwrap().selected = Some(p.prompt().unwrap().owner.panel.children[0]);
    host.fail_restore = true;
    assert!(p.hide_prompt(&mut fonts, true, &mut host).is_err());
    assert_eq!(p.phase(), Phase::Failed);
    assert!(p.group().unwrap().selected.is_some());
    assert_eq!(p.prompt().unwrap().owner.panel.moving, 1);
    assert!(p.show_prompt(&mut fonts, true, &mut host).is_err());
}
