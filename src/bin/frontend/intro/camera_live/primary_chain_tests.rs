//! All eighteen registration boundaries use real typed layouts. No synthetic
//! links, skipped predecessor owners, original files or original resource data.
use super::tests::{catalog, input, panel_fonts};
use super::*;
use crate::intro::camera_live::visual_construction::ImageRef;
use crate::intro::camera_live::{
    main_construction::CompletedMainLayout, process_images::Images,
    ui_text_resources::UiTextResources,
};
use openmt2001::game_data::interface::{PanelMetrics, PanelNames};

fn add_name(model: &mut CpuModel, name: &[u8]) {
    let mut record = [0; 35];
    record[..name.len()].copy_from_slice(name);
    record[33] = 1;
    model.records35.push(record);
}
fn model(entry: registration::Entry) -> CpuModel {
    let mut m = super::super::tests::model(12);
    m.source.panel = entry.id;
    let registration::Descriptor::Model(i) = entry.descriptor else {
        panic!()
    };
    m.source.path = format!("invented/panel-{i}.tm");
    for frame in &mut m.frames {
        frame[0] = [3., -244., 2.];
        frame[1] = [407., -244., 2.];
        frame[2] = [3., -4., 2.];
        frame[3] = [407., -4., 2.];
    }
    while m.parts.len() < 110 {
        m.parts.push(super::super::super::panel_models::CpuPart {
            header: m.parts[0].header,
            indices: vec![0, 1, 2, 3],
        });
    }
    m
}
fn inputs() -> (Arc<ConstructionData>, Vec<CpuModel>) {
    let (old_data, old_models) = catalog();
    let mut d = (*old_data).clone();
    d.layout.metrics = PanelMetrics {
        model_depth_factor: -1.,
        edge_margin: 2.,
        row_height: 13.,
        row_advance: 17.,
        center_factor: 0.5,
        content_inset: 7.,
        bottom_margin: 5.,
        status_line_height: 15.,
        shared_title_height: 19.,
        info_scale: 0.75,
        notice_offset: 3.,
        explanation_height: 23.,
        explanation_top: 11.,
        rights_button_top: 29.,
        amount_inset: 3.,
        title_top: 7.,
        second_pair_top: 31.,
        page_button_top: 9.,
        columns_top: 37.,
        business_final_top: 43.,
        business_button_top: 47.,
        business_row_gap: 13.,
        business_navigation_top: 53.,
        ..Default::default()
    };
    d.layout.names = PanelNames {
        overlay: b"MAIN".to_vec(),
        previous: b"MAIN".to_vec(),
        next: b"MAIN".to_vec(),
        title_first: b"MAIN".to_vec(),
        title_second: b"MAIN".to_vec(),
        window: b"MAIN".to_vec(),
        navigator_window: b"WINDOW".to_vec(),
        navigator_back: b"BACK".to_vec(),
    };
    for region in &mut d.layout.regions {
        region.name = Some(b"MAIN".to_vec());
    }
    for (i, mode) in d.layout.modes.iter_mut().enumerate() {
        mode.name = b"MAIN".to_vec();
        mode.caption = 1;
        mode.button = i as u32;
    }
    d.property.category_titles = [1; 5];
    d.property.row_labels = [1; 3];
    d.property.mode_captions = [1; 3];
    for info in &mut d.property.info {
        info.caption = 1;
    }
    d.layout.currency_prefix_format = b"%s%d".to_vec();
    d.layout.currency_suffix_format = b"%d%s".to_vec();
    let mut models = Vec::new();
    for entry in registration::PRIMARY {
        if !matches!(entry.descriptor, registration::Descriptor::Model(_)) {
            continue;
        }
        let mut m = model(entry);
        let old = old_models
            .iter()
            .find(|m| m.source.panel == entry.id)
            .unwrap();
        m.records35 = old.records35.clone();
        let mut names = Vec::new();
        match entry.id {
            PanelId::G => {
                let r = build_construction::tests::resources();
                names.extend(r.regions.iter().map(|r| r.name.as_bytes().to_vec()));
                names.extend(r.stages.iter().map(|s| s.name.as_bytes().to_vec()));
            }
            PanelId::H => {
                locator_construction::regions(|name| {
                    names.push(name.as_bytes().to_vec());
                    Ok([0.; 4])
                })
                .unwrap();
            }
            PanelId::B => {
                names.extend(
                    business_reports_construction::tests::resources()
                        .region_names
                        .iter()
                        .map(|n| n.as_bytes().to_vec()),
                );
            }
            PanelId::C => {
                let r = city_construction::tests::resources();
                names.extend(r.styles.iter().map(|s| s.name.as_bytes().to_vec()));
                names.extend(r.tabs.iter().map(|t| t.name.as_bytes().to_vec()));
                names.extend([
                    r.names.previous,
                    r.names.next,
                    r.names.title_first,
                    r.names.title_second,
                    r.names.window,
                    r.lower_region.into_bytes(),
                ]);
            }
            PanelId::OtherPrimary(15) => {
                names.extend(
                    [
                        console_construction::OUTPUT_REGION,
                        console_construction::INPUT_REGION,
                    ]
                    .map(|name| name.as_bytes().to_vec()),
                );
            }
            PanelId::Clock => {
                crate::time_panel::retained_regions(|name| {
                    names.push(name.as_bytes().to_vec());
                    Ok([0.; 4])
                })
                .unwrap();
            }
            PanelId::OtherPrimary(8) => {
                crate::auction_notice::Geometry::resolve(|name| {
                    names.push(name.as_bytes().to_vec());
                    Ok([0.; 4])
                })
                .unwrap();
            }
            _ => (),
        }
        for name in names {
            add_name(&mut m, &name);
        }
        models.push(m);
    }
    (Arc::new(d), models)
}
#[derive(Default)]
struct SetupHost {
    gaps: Vec<(usize, i8)>,
    buttons: Option<[WidgetId; 3]>,
    dimensions: usize,
    normalizations: usize,
    measurements: usize,
}
impl cards_construction::Host for SetupHost {
    fn normalize_button_image(&mut self) -> Result<(), String> {
        self.normalizations += 1;
        Ok(())
    }
    fn measure_button_image(&mut self) -> Result<(), String> {
        self.measurements += 1;
        Ok(())
    }
    fn play_card_sound(&mut self, _: bool) -> Result<(), String> {
        panic!("construction must not play")
    }
    fn choose(&mut self, _: u32) -> Result<bool, String> {
        panic!("construction must not choose")
    }
}
impl prompt_construction::Host for SetupHost {
    fn setup_gap_write(&mut self, record: usize, gap: i8) -> Result<(), String> {
        self.gaps.push((record, gap));
        Ok(())
    }
    fn publish_buttons(&mut self, buttons: [WidgetId; 3]) -> Result<(), String> {
        self.buttons = Some(buttons);
        Ok(())
    }
    fn button_dimensions(&mut self) -> Result<[i32; 2], String> {
        self.dimensions += 1;
        Ok([17, 11])
    }
    fn disable_controls(&mut self) -> Result<(), String> {
        panic!("construction must not disable")
    }
    fn enable_control_tree(&mut self, _: u32) -> Result<(), String> {
        panic!("construction must not enable")
    }
    fn restore_controls(&mut self) -> Result<(), String> {
        panic!("construction must not restore")
    }
    fn finish_auction_ui(&mut self) -> Result<(), String> {
        panic!("construction must not finish")
    }
    fn reply(&mut self, _: u64, _: u32, _: u32) -> Result<(), String> {
        panic!("construction must not reply")
    }
    fn dismiss_context(&mut self, _: u32) -> Result<(), String> {
        panic!("construction must not dismiss")
    }
}
fn assert_prefix(p: &Primary, count: usize) {
    let links = &p.group().unwrap().links;
    assert_eq!(links.len(), count);
    assert_eq!(links.tail, Some(registration::PRIMARY[0].id));
    assert_eq!(links.head, Some(registration::PRIMARY[count - 1].id));
    let mut id = links.head;
    for entry in registration::PRIMARY[..count].iter().rev() {
        assert_eq!(id, Some(entry.id));
        id = links.next(entry.id).unwrap();
    }
    assert_eq!(id, None);
}
#[test]
fn all_primary_layouts_register_in_original_order_without_predecessor_fixtures() {
    let (data, models) = inputs();
    let f_entry = registration::PRIMARY
        .iter()
        .find(|e| e.id == PanelId::F)
        .copied()
        .unwrap();
    let a_entry = registration::PRIMARY
        .iter()
        .find(|e| e.id == PanelId::A)
        .copied()
        .unwrap();
    let mut retained = Primitives::navigator(data.clone(), model(f_entry)).unwrap();
    let f_frames = retained
        .resources
        .model(PanelId::F)
        .unwrap()
        .frames
        .as_ptr();
    let mut text = UiTextResources::invented(panel_fonts());
    let font = text.fonts().fonts[&0].clone();
    for slot in 0..6 {
        text.fonts_mut().fonts.insert(slot, font.clone());
    }
    let mut images = Images::invented(1024);
    let mut main = Some(
        CompletedMainLayout::construct_invented(
            &mut retained,
            model(a_entry),
            &mut text,
            &mut images,
        )
        .unwrap(),
    );
    let a_frames = retained
        .resources
        .model(PanelId::A)
        .unwrap()
        .frames
        .as_ptr();
    let a_nodes = main
        .as_ref()
        .unwrap()
        .nodes()
        .map(|n| n as *const _)
        .collect::<Vec<_>>();
    assert!(
        main.as_ref().unwrap().nodes().count() > 60,
        "actual complete Product, not transfer-only fixture"
    );
    let mut p = Primary::new(data, models).unwrap();
    let fonts = text.fonts_mut();
    let resources =
        clock_construction::Input::from_images(b"invented".to_vec(), Vec::new(), &images).unwrap();
    let mut host = SetupHost::default();
    // Every later containing entry rejects before moving any actual owner.
    assert!(p.register_main(&mut main).is_err());
    p.construct_world(&input(), [0; 600], fonts).unwrap();
    assert_prefix(&p, 1);
    p.adopt_navigator(&mut Some(retained)).unwrap();
    assert!(p.register_navigator().is_err());
    assert!(p.construct_city_notice(fonts).is_err());
    p.construct_voting(fonts, [ImageRef::Invalid; 4]).unwrap();
    assert_prefix(&p, 2);
    p.construct_event_list(fonts).unwrap();
    assert_prefix(&p, 3);
    p.construct_chat(fonts, [[ImageRef::Invalid; 3]; 2])
        .unwrap();
    assert_prefix(&p, 4);
    let mut build = build_construction::tests::resources();
    build.images = resources.images.clone();
    p.construct_build_manager(
        &build,
        &build_construction::tests::control_resources(),
        fonts,
    )
    .unwrap();
    assert_prefix(&p, 5);
    p.construct_locator(&locator_construction::tests::resources(), fonts)
        .unwrap();
    assert_prefix(&p, 6);
    p.construct_business_reports(
        &business_reports_construction::tests::resources(),
        &business_reports_construction::tests::control_resources(),
        fonts,
    )
    .unwrap();
    assert_prefix(&p, 7);
    p.construct_cards(fonts, [[ImageRef::Invalid; 3]; 3], b"Drift", &mut host)
        .unwrap();
    assert_prefix(&p, 8);
    p.construct_auction_notice(fonts, [ImageRef::Invalid; 4])
        .unwrap();
    assert_prefix(&p, 9);
    p.construct_prompt(
        fonts,
        [ImageRef::Invalid; 3],
        prompt_construction::InitialText {
            title: b"Silt",
            body: b"Ferns",
            button: b"Go",
        },
        &mut host,
    )
    .unwrap();
    assert_prefix(&p, 10);
    p.construct_bottom(&resources).unwrap();
    assert_prefix(&p, 11);
    assert!(p.register_main(&mut main).is_err());
    assert!(main.is_some());
    p.construct_clock(&resources, fonts).unwrap();
    assert_prefix(&p, 12);
    p.register_main(&mut main).unwrap();
    assert!(main.is_none());
    assert_prefix(&p, 13);
    p.construct_comparison(&comparison_construction::tests::resources(), fonts)
        .unwrap();
    assert_prefix(&p, 14);
    p.construct_city(&city_construction::tests::resources(), fonts)
        .unwrap();
    assert_prefix(&p, 15);
    p.construct_console(fonts, console_construction::tests::resources())
        .unwrap();
    assert_prefix(&p, 16);
    p.register_navigator().unwrap();
    assert_prefix(&p, 17);
    p.construct_city_notice(fonts).unwrap();
    assert_prefix(&p, 18);
    assert_eq!(
        p.main()
            .unwrap()
            .layout
            .nodes()
            .map(|n| n as *const _)
            .collect::<Vec<_>>(),
        a_nodes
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
        f_frames
    );
    assert_eq!(
        p.retained
            .as_ref()
            .unwrap()
            .resources
            .model(PanelId::A)
            .unwrap()
            .frames
            .as_ptr(),
        a_frames
    );
    assert!(p.register_navigator().is_err());
    assert!(
        p.require_complete().is_err(),
        "resource/render/install join remains separate"
    );
    assert_eq!((host.normalizations, host.measurements), (1, 1));
    assert_eq!(host.gaps.len(), 4);
    assert!(host.buttons.is_some());
    assert!(host.dimensions > 0);
}
