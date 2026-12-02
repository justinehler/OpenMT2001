use super::super::tests::{catalog, input, panel_fonts};
use super::*;
#[derive(Default)]
struct HostLog {
    calls: Vec<String>,
    secondary: bool,
    fail: bool,
}
impl Host for HostLog {
    fn track_hover(&mut self, _: [f32; 4], _: [f32; 2]) -> Result<(i32, bool), String> {
        self.calls.push("hover".into());
        Ok((8, true))
    }
    fn secondary_open(&mut self) -> Result<bool, String> {
        self.calls.push("secondary".into());
        Ok(self.secondary)
    }
    fn select_group(&mut self, group: i32) -> Result<(), String> {
        self.calls.push(format!("select:{group}"));
        if self.fail {
            Err("invented camera failure".into())
        } else {
            Ok(())
        }
    }
}
fn owners() -> (Primary, Option<Primitives>, Fonts) {
    let (data, models) = catalog();
    let mut f = super::super::super::tests::model(2);
    f.source.panel = PanelId::F;
    f.source.path = "invented/panel-0.tm".into();
    let retained = Primitives::navigator(data.clone(), f).unwrap();
    let mut p = Primary::new(data, models).unwrap();
    let mut fonts = panel_fonts();
    p.construct_world(&input(), [0; 600], &mut fonts).unwrap();
    (p, Some(retained), fonts)
}
fn preceding() -> (Primary, Fonts) {
    let (mut p, mut retained, fonts) = owners();
    p.adopt_navigator(&mut retained).unwrap();
    assert!(retained.is_none());
    for entry in &registration::PRIMARY[1..16] {
        p.group.as_mut().unwrap().links.register(entry.id).unwrap();
    }
    (p, fonts)
}
#[test]
fn navigator_transfers_existing_buffers_caption_and_layout_then_registers_seventeenth() {
    let (mut p, mut retained, _fonts) = owners();
    let before = retained.as_ref().unwrap();
    let frames = before.resources.model(PanelId::F).unwrap().frames.as_ptr();
    let descriptor = before.resources.descriptor(PanelId::F).unwrap().definition;
    let trace = before.steps.clone();
    let caption_bytes = before.texts[&(0x58cdb0 + 0x188)].group.bytes.as_ptr();
    p.adopt_navigator(&mut retained).unwrap();
    assert!(retained.is_none());
    assert_eq!(
        p.retained.as_ref().unwrap().steps,
        trace,
        "no constructor/bind replay"
    );
    assert_eq!(
        p.retained
            .as_ref()
            .unwrap()
            .resources
            .model(PanelId::F)
            .unwrap()
            .frames
            .as_ptr(),
        frames
    );
    assert_eq!(
        p.retained
            .as_ref()
            .unwrap()
            .resources
            .descriptor(PanelId::F)
            .unwrap()
            .definition,
        descriptor
    );
    assert_eq!(
        p.navigator().unwrap().owner.caption.group.bytes.as_ptr(),
        caption_bytes
    );
    assert!(
        !p.retained
            .as_ref()
            .unwrap()
            .texts
            .contains_key(&(0x58cdb0 + 0x188))
    );
    assert!(!p.retained.as_ref().unwrap().panels.contains_key(&0x58cdb0));
    assert!(!p.builder.resources.models.contains_key(&PanelId::F));
    assert!(p.register_navigator().is_err());
    assert!(p.show_navigator().is_err());
    for entry in &registration::PRIMARY[1..16] {
        p.group.as_mut().unwrap().links.register(entry.id).unwrap();
    }
    p.register_navigator().unwrap();
    assert_eq!(p.group().unwrap().links.len(), 17);
    assert_eq!(p.group().unwrap().links.head, Some(PanelId::F));
    assert_eq!(
        p.group().unwrap().links.next(PanelId::F).unwrap(),
        Some(PanelId::OtherPrimary(15))
    );
    assert_eq!(
        p.navigator().unwrap().owner.events,
        [
            ConstructionEvent::Bound,
            ConstructionEvent::LayoutReturned,
            ConstructionEvent::Registered
        ]
    );
    assert!(p.navigator().unwrap().owner.panel.children.is_empty());
    assert_eq!(p.navigator().unwrap().bounds, p.navigator().unwrap().second);
    assert!(p.register_navigator().is_err());
    assert!(p.require_complete().is_err());
}
#[test]
fn navigator_visibility_reset_and_events_retain_resources_and_failure_guard() {
    let (mut p, _fonts) = preceding();
    p.register_navigator().unwrap();
    let frames = p
        .retained
        .as_ref()
        .unwrap()
        .resources
        .model(PanelId::F)
        .unwrap()
        .frames
        .as_ptr();
    let mut host = HostLog::default();
    p.show_navigator().unwrap();
    let n = p.navigator.as_mut().unwrap();
    n.reset().unwrap();
    n.event(4, 0, &mut host).unwrap();
    assert_eq!(n.enabled, 1);
    n.event(5, 0, &mut host).unwrap();
    assert_eq!(host.calls.last().unwrap(), "select:8");
    n.event(6, 0, &mut host).unwrap();
    assert_eq!(n.enabled, 0);
    n.event(12, 1, &mut host).unwrap();
    assert_eq!(n.enabled, 0);
    n.event(12, 0, &mut host).unwrap();
    assert_eq!(n.enabled, 1);
    host.secondary = true;
    let count = host
        .calls
        .iter()
        .filter(|c| c.starts_with("select"))
        .count();
    n.event(5, 0, &mut host).unwrap();
    assert_eq!(
        count,
        host.calls
            .iter()
            .filter(|c| c.starts_with("select"))
            .count()
    );
    n.hide(p.group.as_mut().unwrap()).unwrap();
    assert_eq!(n.owner.panel.requested, 0);
    n.show().unwrap();
    host.secondary = false;
    host.fail = true;
    assert!(n.event(5, 0, &mut host).is_err());
    let calls = host.calls.clone();
    assert!(n.event(5, 0, &mut host).is_err());
    assert_eq!(calls, host.calls);
    assert_eq!(
        p.retained
            .as_ref()
            .unwrap()
            .resources
            .model(PanelId::F)
            .unwrap()
            .frames
            .as_ptr(),
        frames
    );
}
#[test]
fn navigator_rejects_foreign_owner_without_consumption_or_catalog_mutation() {
    let (mut p, mut retained, _fonts) = owners();
    let (foreign, _, _) = owners();
    p.builder.data = foreign.builder.data;
    assert!(p.adopt_navigator(&mut retained).is_err());
    assert!(retained.is_some());
    assert!(p.navigator().is_none());
    assert!(p.builder.resources.models.contains_key(&PanelId::F));
    let (mut p, mut retained, _fonts) = owners();
    p.adopt_navigator(&mut retained).unwrap();
    assert!(p.adopt_navigator(&mut retained).is_err());
}
