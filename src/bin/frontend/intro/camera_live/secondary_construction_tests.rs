use super::super::super::case_zero_text::fixtures;
use super::super::tests as primitive;
use super::*;
pub(super) fn secondary() -> Secondary {
    let mut data = (*primitive::data()).clone();
    let models = (0..values::FRONTEND_PANEL_COUNT)
        .map(|i| {
            let path = format!("authored/secondary-{i}.tm");
            data.models.frontend[i] = path.as_bytes().to_vec();
            let mut model = primitive::model(3);
            model.source.panel = PanelId::Frontend(i as u8);
            model.source.path = path;
            model
        })
        .collect();
    Secondary::new(Arc::new(data), models, None).unwrap()
}
pub(super) fn fonts() -> Fonts {
    let mut f = fixtures::fonts();
    let font = f.fonts[&0].clone();
    for id in 1..6 {
        f.fonts.insert(id, font.clone());
    }
    f
}
pub(super) fn actions<const N: usize>() -> [ActionResource<'static>; N] {
    std::array::from_fn(|_| ActionResource {
        region: "main",
        identifier: 7,
        rgb: [31, 57, 91],
    })
}
#[derive(Default)]
struct Host {
    mode: i32,
    events: Vec<String>,
    fail: bool,
}
impl resume_construction::Host for Host {
    fn mode(&mut self) -> Result<i32, String> {
        self.events.push("query".into());
        Ok(self.mode)
    }
    fn set_mode(&mut self, m: i32) -> Result<(), String> {
        self.events.push(format!("mode {m}"));
        if self.fail {
            return Err("authored mode failure".into());
        }
        self.mode = m;
        Ok(())
    }
    fn pause(&mut self, p: bool) -> Result<(), String> {
        self.events.push(format!("pause {p}"));
        Ok(())
    }
    fn restore_options(&mut self) -> Result<(), String> {
        self.events.push("restore".into());
        Ok(())
    }
    fn present(&mut self, p: PanelId) -> Result<(), String> {
        self.events.push(format!("present {p:?}"));
        Ok(())
    }
    fn confirm_quit(&mut self) -> Result<(), String> {
        self.events.push("confirm".into());
        Ok(())
    }
    fn release_prompt(&mut self) -> Result<(), String> {
        self.events.push("release".into());
        Ok(())
    }
    fn finish_city(&mut self) -> Result<(), String> {
        self.events.push("finish".into());
        Ok(())
    }
}
#[test]
fn resume_copies_catalog_then_retains_order_aliases_and_registration() {
    let mut s = secondary();
    assert_eq!(
        s.builder.resources.descriptors.len(),
        values::FRONTEND_PANEL_COUNT
    );
    assert!(s.show_resume(&mut Host::default(), false, false).is_err());
    s.construct_resume(&mut fonts(), &actions()).unwrap();
    let r = s.resume().unwrap();
    assert_eq!(r.owner.panel.group, Group::Secondary);
    assert_eq!(
        r.owner.descriptor,
        DescriptorIdentity::Archive(PanelId::Frontend(0))
    );
    assert_eq!(
        r.owner
            .panel
            .children
            .iter()
            .map(|i| i.kind)
            .collect::<Vec<_>>(),
        (0..4)
            .map(super::super::super::ui_graph::WidgetKind::FrontendChild)
            .collect::<Vec<_>>()
    );
    for (allocation, &slot) in values::RESUME_ACTION_SLOTS.iter().enumerate() {
        assert_eq!(r.slots[slot], Some(allocation));
    }
    assert_eq!(
        r.actions
            .iter()
            .map(|a| a.visual.caption.group.count)
            .collect::<Vec<_>>(),
        [1; 4]
    );
    assert_eq!(s.group.links.head, Some(PanelId::Frontend(0)));
    assert!(s.construct_resume(&mut fonts(), &actions()).is_err());
    assert!(s.require_complete().is_err());
}
#[test]
fn resume_lifecycle_keeps_children_and_orders_synchronous_effects() {
    let mut s = secondary();
    s.construct_resume(&mut fonts(), &actions()).unwrap();
    let identity = &*s.resume().unwrap().actions[1] as *const Action;
    let mut h = Host {
        mode: 13,
        ..Default::default()
    };
    s.show_resume(&mut h, false, true).unwrap();
    assert_eq!(h.events, ["query", "query", "mode 4", "pause true"]);
    assert!(s.resume().unwrap().actions[1].disabled());
    s.show_resume(&mut h, false, false).unwrap();
    assert_eq!(h.events.len(), 4);
    s.reset_resume().unwrap();
    s.group.selected = Some(s.resume().unwrap().owner.panel.children[0]);
    s.resume_event(&mut h, 12, 0, false).unwrap();
    assert_eq!(&h.events[4..], ["restore", "mode 13", "pause false"]);
    assert!(s.group.selected.is_none());
    assert_eq!(identity, &*s.resume().unwrap().actions[1] as *const Action);
    assert_eq!(s.resume().unwrap().actions[1].visual.caption.group.count, 1);
    s.show_resume(&mut h, true, false).unwrap();
    s.resume_event(&mut h, 12, 3, true).unwrap();
    s.resume_reply(&mut h, 0).unwrap();
    assert_eq!(
        &h.events[h.events.len() - 3..],
        ["confirm", "release", "finish"]
    );
}
#[test]
fn resume_failure_retains_prefix_and_closes_replay() {
    let mut s = secondary();
    let mut resources = actions();
    resources[2].identifier = u32::MAX;
    assert!(s.construct_resume(&mut fonts(), &resources).is_err());
    assert_eq!(s.resume().unwrap().actions.len(), 3);
    assert_eq!(s.group.links.len(), 0);
    assert!(s.failed());
    assert!(s.construct_resume(&mut fonts(), &actions()).is_err());
    let mut s = secondary();
    s.construct_resume(&mut fonts(), &actions()).unwrap();
    let mut h = Host {
        mode: 17,
        fail: true,
        ..Default::default()
    };
    assert!(s.show_resume(&mut h, false, false).is_err());
    assert!(s.failed());
    assert_eq!(s.resume().unwrap().owner.panel.requested, 1);
    assert_eq!(s.resume().unwrap().owner.panel.moving, 1);
    assert!(s.hide_resume().is_err());
}
