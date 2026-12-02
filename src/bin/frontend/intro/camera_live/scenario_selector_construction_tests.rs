use super::super::super::super::visual_construction::ImageRef;
use super::super::super::frontend_test_support as fixture;
use super::*;
fn resources() -> Resources<'static> {
    Resources {
        actions: std::array::from_fn(|i| ActionResource {
            region: "MAIN",
            identifier: 7,
            rgb: [i as u8, 13, 17],
        }),
        regions: ["MAIN"; 19],
        captions: [7; 8],
        caption_color: 0x7391abc3,
        radio_images: [271, 279],
        scroll: ScrollResources {
            metric: [8, 10],
            arrow_metric: [7, 9],
            previous: [ImageRef::Null; 4],
            next: [ImageRef::Invalid; 4],
        },
    }
}
fn builder() -> Builder {
    let mut b = fixture::builder(9, &["MAIN"]);
    let model = b.resources.models.get_mut(&PanelId::Frontend(9)).unwrap();
    model.parts[0].indices = vec![0, 1, 2];
    for f in &mut model.frames {
        f[0] = [0., -20., 3.];
        f[1] = [320., -20., 3.];
        f[2] = [0., -220., 3.];
    }
    b
}
fn ready() -> (ScenarioSelector, PointerGroup) {
    let mut b = builder();
    let mut p = ScenarioSelector::begin(&mut b).unwrap();
    p.layout(&mut b, &mut fixture::fonts(), &resources())
        .unwrap();
    let mut g = fixture::group(9);
    p.owner.register_in_group(&mut g).unwrap();
    (p, g)
}
fn level() -> Level {
    Level {
        handle: 43,
        identifier: 73,
        tutorial: false,
        unlocked: true,
        kind: 0,
        completed: [false; 3],
        title: Caption::Bytes(b"Aster".to_vec()),
        description: Caption::Bytes(b"Cedar".to_vec()),
        localized: false,
    }
}
#[derive(Default)]
struct Peer {
    selected: Option<Level>,
    events: Vec<&'static str>,
    difficulties: Vec<usize>,
    targets: Vec<PanelId>,
    fail_selection: bool,
}
impl Host for Peer {
    fn next_level(&mut self, p: Option<u64>) -> Result<Option<Level>, String> {
        self.events.push("next");
        Ok(match p {
            None => Some(Level {
                handle: 41,
                tutorial: true,
                ..level()
            }),
            Some(41) => Some(level()),
            Some(43) => None,
            _ => return Err("authored iterator handle".into()),
        })
    }
    fn select_level(&mut self, id: i32) -> Result<(), String> {
        assert_eq!(id, 73);
        self.events.push("select");
        if self.fail_selection {
            return Err("authored selection refusal".into());
        }
        self.selected = Some(level());
        Ok(())
    }
    fn selected_level(&mut self) -> Result<Option<Level>, String> {
        Ok(self.selected.clone())
    }
    fn apply_difficulty(&mut self, i: usize) -> Result<(), String> {
        self.difficulties.push(i);
        Ok(())
    }
    fn click_sound(&mut self) -> Result<(), String> {
        self.events.push("sound");
        Ok(())
    }
    fn present(&mut self, p: PanelId) -> Result<(), String> {
        self.targets.push(p);
        Ok(())
    }
}
fn runtime() -> RuntimeResources {
    RuntimeResources {
        space: b"|".to_vec(),
        detail_title: 7,
    }
}
#[test]
fn construction_retains_distinct_lists_children_and_exact_registration() {
    let (p, g) = ready();
    assert_eq!(p.owner.panel.children.len(), 17);
    assert_eq!(p.actions.len(), 2);
    assert_eq!(p.labels.len(), 8);
    assert_eq!(p.label_keys, values::SCENARIO_LABEL_KEYS);
    assert_eq!(p.radios.len(), 3);
    assert_eq!(p.scrolls.len(), 2);
    assert!(p.details.as_ref().unwrap().product.is_some());
    assert_eq!(p.list.as_ref().unwrap().selectable, 1);
    assert_eq!(g.links.len(), 10);
    assert_eq!(g.links.head, Some(PanelId::Frontend(9)));
    assert!(p.labels.iter().all(|t| t.text.group.count == 1));
}
#[test]
fn show_enumerates_filtered_levels_and_selects_pending_with_same_details() {
    let (mut p, mut g) = ready();
    let mut h = Peer::default();
    let mut f = fixture::fonts();
    let r = runtime();
    let details = &p
        .details
        .as_ref()
        .unwrap()
        .product
        .as_ref()
        .unwrap()
        .primary as *const _;
    p.show(&mut f, &mut h, &r).unwrap();
    assert_eq!(p.owner.panel.block34d, 1);
    assert_eq!(p.list.as_ref().unwrap().row_value(0).unwrap(), 73);
    assert!(!p.actions[0].disabled());
    assert_eq!(h.selected.as_ref().unwrap().identifier, 73);
    assert!(
        p.details
            .as_ref()
            .unwrap()
            .product
            .as_ref()
            .unwrap()
            .primary
            .group
            .count
            > 0
    );
    assert_eq!(h.difficulties, vec![0]);
    let calls = h.events.len();
    p.show(&mut f, &mut h, &r).unwrap();
    assert_eq!(h.events.len(), calls);
    p.radio_phase(&mut h, 1, 2, 0).unwrap();
    p.radio_phase(&mut h, 1, 4, 173).unwrap();
    assert_eq!(h.difficulties, vec![0, 1]);
    assert_eq!(p.radios[0].active, 0);
    assert_eq!(p.radios[1].active, 1);
    p.reset().unwrap();
    assert_eq!(
        details,
        &p.details
            .as_ref()
            .unwrap()
            .product
            .as_ref()
            .unwrap()
            .primary as *const _
    );
    p.event(&mut f, &mut h, &mut g, &r, 12, 0, 0).unwrap();
    assert_eq!(p.owner.panel.block34d, 0);
    assert_eq!(
        h.targets,
        vec![PanelId::Frontend(values::SCENARIO_TARGETS[0])]
    );
}
#[test]
fn packed_details_reset_scratch_and_keep_retained_three_texts() {
    let (mut p, _) = ready();
    let mut h = Peer {
        selected: Some(Level {
            description: Caption::Id(7),
            localized: true,
            ..level()
        }),
        ..Default::default()
    };
    let mut f = fixture::fonts();
    let product = p.details.as_mut().unwrap().product.as_mut().unwrap();
    product.scratch.append_packed(&mut f, 7).unwrap();
    assert!(product.scratch.group.count > 0);
    p.refresh_details(&mut f, &mut h, &runtime()).unwrap();
    let product = p.details.as_ref().unwrap().product.as_ref().unwrap();
    assert_eq!(product.scratch.group.count, 0);
    assert_eq!(product.value, 2);
    assert!(product.primary.group.count > 0);
}
#[test]
fn failure_keeps_real_construction_prefix_and_selected_row() {
    let mut b = builder();
    let mut p = ScenarioSelector::begin(&mut b).unwrap();
    let mut r = resources();
    r.captions[7] = u32::MAX;
    assert!(p.layout(&mut b, &mut fixture::fonts(), &r).is_err());
    assert!(p.details.is_some());
    assert!(p.list.is_some());
    assert_eq!(p.radios.len(), 3);
    assert_eq!(p.labels.len(), 8);
    assert!(
        p.layout(&mut b, &mut fixture::fonts(), &resources())
            .is_err()
    );
    let (mut p, _) = ready();
    let mut h = Peer {
        fail_selection: true,
        ..Default::default()
    };
    assert!(p.show(&mut fixture::fonts(), &mut h, &runtime()).is_err());
    assert_eq!(p.owner.panel.moving, 1);
    assert!(p.actions[0].disabled());
    assert_eq!(p.list.as_ref().unwrap().first_selected().unwrap(), 0);
}
