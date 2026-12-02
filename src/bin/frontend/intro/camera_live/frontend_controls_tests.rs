use super::super::super::ui_graph::WidgetKind;
use super::super::frontend_test_support as fixture;
use super::*;
fn id(key: u32) -> WidgetId {
    WidgetId {
        panel: PanelId::Frontend(1),
        kind: WidgetKind::FrontendChild(key),
    }
}
fn resources() -> ScrollResources {
    ScrollResources {
        metric: [8, 10],
        arrow_metric: [7, 9],
        previous: [ImageRef::Null; 4],
        next: [ImageRef::Invalid; 4],
    }
}
#[derive(Default)]
struct Host {
    rows: Vec<(u32, i32)>,
    scrolls: Vec<(u32, i32)>,
}
impl RowEvents for Host {
    fn selected(&mut self, key: u32, index: i32) -> Result<(), String> {
        self.rows.push((key, index));
        Ok(())
    }
}
impl ScrollEvents for Host {
    fn changed(&mut self, key: u32, index: i32) -> Result<(), String> {
        self.scrolls.push((key, index));
        Ok(())
    }
}
#[test]
fn row_group_retains_text_capacity_markers_and_synchronous_selection() {
    let mut f = fixture::fonts();
    let mut rows = Box::new(RowGroup::new(id(7), 41, [4., 9., 244., 159.]));
    assert!(rows.set_capacity(&mut f, 5).is_err());
    rows.initialize(&mut f).unwrap();
    let text = &rows.text.text as *const Text;
    assert_eq!(rows.text.text.font, values::FRONTEND_ROW_FONT);
    assert_eq!(rows.text.text.gap, values::FRONTEND_ROW_GAP);
    rows.set_capacity(&mut f, 5).unwrap();
    rows.append(&mut f, 0, b"Quartz").unwrap();
    rows.set_marker(0, 17);
    rows.identify(&mut f, 1, 7).unwrap();
    rows.set_marker(1, 23);
    let mut host = Host::default();
    rows.select(1, &mut host).unwrap();
    assert_eq!(host.rows, [(41, 1)]);
    assert_eq!(rows.selected, Some(1));
    assert_eq!(rows.marker(1), 23);
    assert_eq!(rows.marker(-1), -1);
    assert!(rows.select(-1, &mut host).is_err());
    assert_eq!(host.rows.len(), 1);
    rows.clear_selection().unwrap();
    assert_eq!(rows.selected, Some(-1));
    rows.set_capacity(&mut f, 3).unwrap();
    assert_eq!(rows.count, Some(0));
    assert_eq!(rows.markers, [-1; 3]);
    assert_eq!(text, &rows.text.text as *const Text);
    assert!(rows.initialize(&mut f).is_err());
    assert!(
        rows.set_capacity(&mut f, values::FRONTEND_ROW_CAPACITY_LIMIT + 1)
            .is_err()
    );
}
#[test]
fn row_failure_retains_first_writers_without_replaying() {
    let mut f = fixture::fonts();
    f.fonts.remove(&values::FRONTEND_ROW_FONT);
    let mut rows = RowGroup::new(id(2), 53, [3., 8., 90., 60.]);
    assert!(rows.initialize(&mut f).is_err());
    assert_eq!(rows.field2420, Some(0));
    assert_eq!(rows.text.text.font, values::FRONTEND_ROW_FONT);
    assert_eq!(rows.selected, None);
    assert!(rows.initialize(&mut fixture::fonts()).is_err());
}
#[test]
fn ordinary_list_reuses_real_three_text_constructor_and_retains_failed_birth() {
    let mut f = fixture::fonts();
    let mut list = Box::new(OrdinaryList::new(id(9), 61, [4., 9., 244., 159.]));
    list.initialize(&mut f).unwrap();
    let product = list.product.as_ref().unwrap();
    let first = &product.primary as *const Text;
    let second = &product.secondary as *const Text;
    assert_ne!(first, second);
    assert_eq!(product.chosen, -1);
    assert_eq!(product.value, 0);
    assert_eq!(list.field18, 0);
    list.clear(&mut f).unwrap();
    assert_eq!(
        first,
        &list.product.as_ref().unwrap().primary as *const Text
    );
    assert!(list.initialize(&mut f).is_err());
    let mut bad = OrdinaryList::new(id(11), 79, [0., 0., 20., f32::NAN]);
    assert!(bad.initialize(&mut f).is_err());
    assert!(bad.birth.is_some());
    assert!(bad.product.is_none());
    assert!(bad.initialize(&mut f).is_err());
}
#[test]
fn scroll_owns_two_arrows_and_reuses_them_across_synchronous_updates() {
    let mut scroll = Box::new(Scroll::new(id(13), 83, true));
    scroll.initialize(12, 23, 137, &resources()).unwrap();
    assert_eq!(scroll.track, [12., 35., 20., 148.]);
    let previous = &**scroll.previous.as_ref().unwrap() as *const Visual;
    assert_eq!(
        scroll.previous.as_ref().unwrap().caption.bounds,
        [12., 23., 19., 32.]
    );
    assert_eq!(
        scroll.next.as_ref().unwrap().caption.bounds,
        [12., 150., 19., 159.]
    );
    assert_eq!(
        scroll.previous.as_ref().unwrap().images[&0x300],
        ImageRef::Null
    );
    let mut host = Host::default();
    scroll.extent = 37.;
    scroll.apply(11, &mut host).unwrap();
    assert_eq!(host.scrolls, [(83, 11)]);
    assert_eq!(
        previous,
        &**scroll.previous.as_ref().unwrap() as *const Visual
    );
    let mut rows = RowGroup::new(id(17), 89, [4., 9., 244., 159.]);
    rows.initialize(&mut fixture::fonts()).unwrap();
    rows.attach(&mut scroll).unwrap();
    assert_eq!(rows.indicator, Some(scroll.id));
    assert_eq!(scroll.extent, 0.);
    assert_eq!(scroll.attached, None);
    assert!(scroll.initialize(0, 0, 100, &resources()).is_err());
}

#[test]
fn attached_list_and_row_mutations_reach_the_same_scroll_owner() {
    let mut fonts = fixture::fonts();
    let mut scroll = Scroll::new(id(23), 97, true);
    scroll.initialize(12, 23, 137, &resources()).unwrap();
    let mut list = OrdinaryList::new(id(29), 101, [4., 9., 244., 159.]);
    list.initialize(&mut fonts).unwrap();
    list.indicator = Some(scroll.id);
    let text = &list.product.as_ref().unwrap().primary as *const Text;
    scroll.extent = 37.;
    list.clear_with_scroll(&mut fonts, Some(&mut scroll))
        .unwrap();
    assert_eq!(scroll.extent, 0.);
    assert_eq!(text, &list.product.as_ref().unwrap().primary as *const Text);
    assert!(list.clear(&mut fonts).is_err());
    assert_eq!(list.product.as_ref().unwrap().primary.group.count, 0);
    let mut rows = RowGroup::new(id(31), 103, [4., 9., 244., 10.]);
    rows.initialize(&mut fonts).unwrap();
    rows.set_capacity(&mut fonts, 3).unwrap();
    rows.attach(&mut scroll).unwrap();
    rows.append(&mut fonts, 0, b"Aster").unwrap();
    assert_eq!(scroll.extent, 0.);
    rows.append_with_scroll(&mut fonts, 1, b"Cedar", Some(&mut scroll))
        .unwrap();
    assert_eq!(scroll.extent, 1.);
    assert!(rows.append(&mut fonts, 2, b"Birch").is_err());
    assert_eq!(rows.count, Some(3));
    assert_eq!(scroll.extent, 1.);
}
