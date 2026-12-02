use super::super::tests::{input, panel_fonts, primary};
use super::*;
#[derive(Default)]
struct HostLog {
    calls: Vec<String>,
    reject: bool,
    fail: bool,
}
impl Host for HostLog {
    fn normalize_button_image(&mut self) -> Result<(), String> {
        self.calls.push("normalize".into());
        Ok(())
    }
    fn measure_button_image(&mut self) -> Result<(), String> {
        self.calls.push("measure".into());
        Ok(())
    }
    fn play_card_sound(&mut self, negative: bool) -> Result<(), String> {
        self.calls.push(format!("sound:{negative}"));
        if self.fail {
            Err("invented sound failure".into())
        } else {
            Ok(())
        }
    }
    fn choose(&mut self, key: u32) -> Result<bool, String> {
        self.calls.push(format!("choose:{key}"));
        Ok(!self.reject)
    }
}
fn images() -> [[ImageRef; 3]; 3] {
    [[ImageRef::Null; 3]; 3]
}
/// Invented link topology tests the registration boundary, not missing layouts.
fn preceding() -> (Primary, Fonts) {
    let mut p = primary();
    let mut fonts = panel_fonts();
    p.construct_world(&input(), [0; 600], &mut fonts).unwrap();
    for e in &registration::PRIMARY[1..7] {
        p.group.as_mut().unwrap().links.register(e.id).unwrap();
    }
    (p, fonts)
}
#[test]
fn cards_preserve_constructor_order_labels_and_eighth_slot() {
    use ConstructionEvent as E;
    let (mut p, mut fonts) = preceding();
    let mut host = HostLog::default();
    p.construct_cards(&mut fonts, images(), b"Draft", &mut host)
        .unwrap();
    let c = p.cards().unwrap();
    assert_eq!(
        c.owner.descriptor,
        DescriptorIdentity::Archive(PanelId::OtherPrimary(7))
    );
    assert_eq!(
        c.actions.iter().map(|a| a.key).collect::<Vec<_>>(),
        values::CARD_ACTION_KEYS
    );
    assert_eq!(
        c.owner.events,
        std::iter::once(E::Bound)
            .chain(values::CARD_ACTION_KEYS.map(E::Child))
            .chain([E::LayoutReturned, E::Registered])
            .collect::<Vec<_>>()
    );
    assert_eq!(
        c.labels[1].text.group.row(0).unwrap(),
        fonts.map(b"Draft").unwrap()
    );
    assert!(c.actions.iter().all(|a| a.visible));
    assert_eq!(c.owner.panel.children.len(), 4);
    assert!(c.labels[0].text.bounds[2] > 0.);
    assert_eq!(host.calls, ["normalize", "measure"]);
    assert_eq!(p.group().unwrap().links.len(), 8);
    assert_eq!(
        p.group().unwrap().links.head,
        Some(PanelId::OtherPrimary(7))
    );
    assert_eq!(
        p.group()
            .unwrap()
            .links
            .next(PanelId::OtherPrimary(7))
            .unwrap(),
        Some(PanelId::B)
    );
    assert!(p.require_complete().is_err());
    assert!(
        p.construct_cards(&mut fonts, images(), b"repeat", &mut host)
            .is_err()
    );
}
#[test]
fn cards_show_hide_reset_and_rejected_action_retain_owners() {
    let (mut p, mut fonts) = preceding();
    let mut host = HostLog::default();
    p.construct_cards(&mut fonts, images(), b"Retain", &mut host)
        .unwrap();
    let c = p.cards.as_mut().unwrap();
    let children = c
        .actions
        .iter()
        .map(|a| &**a as *const _)
        .collect::<Vec<_>>();
    c.show(-5, &mut host).unwrap();
    let calls = host.calls.clone();
    c.show(99, &mut host).unwrap();
    assert_eq!(calls, host.calls);
    host.reject = true;
    c.event(12, 1, p.group.as_mut().unwrap(), &mut host)
        .unwrap();
    assert_eq!(c.owner.panel.requested, 1);
    c.tint = 0x123456;
    c.reset().unwrap();
    assert_eq!(c.tint, 0x123456);
    p.group.as_mut().unwrap().selected = Some(c.owner.panel.children[0]);
    c.event(12, 0, p.group.as_mut().unwrap(), &mut host)
        .unwrap();
    assert_eq!(c.owner.panel.requested, 0);
    assert_eq!(p.group.as_ref().unwrap().selected, None);
    assert_eq!(
        children,
        c.actions
            .iter()
            .map(|a| &**a as *const _)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        c.labels[1].text.group.row(0).unwrap(),
        fonts.map(b"Retain").unwrap()
    );
}
#[test]
fn cards_reject_skipped_slot_and_failed_layout_or_refresh_replay() {
    let mut p = primary();
    let mut fonts = panel_fonts();
    let mut host = HostLog::default();
    assert!(
        p.construct_cards(&mut fonts, images(), b"draft", &mut host)
            .is_err()
    );
    assert!(p.cards().is_none());
    let (mut p, mut fonts) = preceding();
    fonts.fonts.remove(&values::CARD_BUTTON_FONT);
    assert!(
        p.construct_cards(&mut fonts, images(), b"draft", &mut host)
            .is_err()
    );
    assert_eq!(p.phase(), Phase::Failed);
    assert!(p.cards().unwrap().actions.is_empty());
    assert_eq!(p.group().unwrap().links.len(), 7);
    assert!(
        p.cards
            .as_mut()
            .unwrap()
            .layout(&mut p.builder, &mut fonts, images(), b"draft", &mut host)
            .is_err()
    );
    let (mut p, mut fonts) = preceding();
    p.construct_cards(&mut fonts, images(), b"draft", &mut host)
        .unwrap();
    let c = p.cards.as_mut().unwrap();
    host.fail = true;
    assert!(c.show(99, &mut host).is_err());
    assert_eq!(c.owner.panel.moving, 1);
    let calls = host.calls.clone();
    assert!(c.show(99, &mut host).is_err());
    assert!(c.reset().is_err());
    assert_eq!(host.calls, calls);
}
