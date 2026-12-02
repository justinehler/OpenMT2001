use super::super::super::visual_construction::ImageRef;
use super::super::tests as primitive;
use super::*;
use crate::intro::camera_live::ui_graph::{PanelId, WidgetKind};
use crate::ui_text::case_zero_text::fixtures;
use openmt2001::gameplay_values::panels as values;
use prompt_construction::{Host, InitialText};

pub(super) fn tertiary() -> Tertiary {
    let mut data = (*primitive::data()).clone();
    let models = (0..data.models.auction.len())
        .map(|i| {
            let path = format!("authored/stage-{i}.tm");
            data.models.auction[i] = path.as_bytes().to_vec();
            let mut model = primitive::model(2);
            model.source.panel = PanelId::Auction(i as u8);
            model.source.path = path;
            if i == 2 {
                for frame in &mut model.frames {
                    for vertex in frame {
                        vertex[0] *= 11.;
                        vertex[1] *= 5.;
                    }
                }
            }
            let mut names = vec![
                "PROMPT_MAIN_BACKING".to_string(),
                "PROMPT_TITLE_AREA".to_string(),
                "PROMPT_PORTRAIT".to_string(),
                "AUCTION_LAYOUT_TITLE".to_string(),
                "AUCTION_LAYOUT_BACKING".to_string(),
                "AUCTION_LAYOUT_AREA".to_string(),
                "AUCTION_MAP_TITLE".to_string(),
                "AUCTION_MAP_AREA".to_string(),
                "AUCTION_MAP_BACKING".to_string(),
                "AUCTION_BID_BID_AMOUNT".to_string(),
                "AUCTION_BID50".to_string(),
                "AUCTION_BID100".to_string(),
                "AUCTION_BID500".to_string(),
                "AUCTION_PULLOUT_BUTTON".to_string(),
                "AUCTION_PASS_BUTTON".to_string(),
                "AUCTION_TIMER_TITLE_LABEL".to_string(),
                "AUCTION_TIMER_TIMER_AREA".to_string(),
                "AUCTION_TIMER_BACKING".to_string(),
                "AUCTION_TOP_SALE_AREA".to_string(),
                "AUCTION_TOP_BID_INFO_LABEL".to_string(),
                "AUCTION_TOP_BACKING".to_string(),
            ];
            crate::time_panel::retained_regions(|name| {
                names.push(name.to_string());
                Ok([0.; 4])
            })
            .unwrap();
            for name in names {
                let mut record = [0; 35];
                record[..name.len()].copy_from_slice(name.as_bytes());
                record[33] = 1;
                model.records35.push(record);
            }
            model
        })
        .collect();
    Tertiary::new(Arc::new(data), models).unwrap()
}
pub(super) fn fonts() -> Fonts {
    let mut fonts = fixtures::fonts();
    let font = fonts.fonts[&0].clone();
    for i in 1..10 {
        fonts.fonts.insert(i, font.clone());
    }
    fonts
}
#[derive(Default)]
pub(super) struct HostLog {
    pub calls: Vec<String>,
    pub fail_gap: Option<usize>,
}
impl Host for HostLog {
    fn setup_gap_write(&mut self, record: usize, _gap: i8) -> Result<(), String> {
        self.calls.push(format!("gap:{record}"));
        if self.fail_gap == Some(record) {
            Err("authored failure".into())
        } else {
            Ok(())
        }
    }
    fn publish_buttons(&mut self, buttons: [WidgetId; 3]) -> Result<(), String> {
        assert_eq!(buttons.map(|b| b.panel), [PanelId::Auction(6); 3]);
        assert_eq!(
            buttons.map(|b| b.kind),
            [
                WidgetKind::AuctionChild(0),
                WidgetKind::AuctionChild(1),
                WidgetKind::AuctionChild(2)
            ]
        );
        self.calls.push("publish".into());
        Ok(())
    }
    fn button_dimensions(&mut self) -> Result<[i32; 2], String> {
        self.calls.push("size".into());
        Ok([13, 9])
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
        Ok(())
    }
    fn finish_auction_ui(&mut self) -> Result<(), String> {
        self.calls.push("finish".into());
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
pub(super) fn modal(t: &mut Tertiary, f: &mut Fonts, host: &mut HostLog) -> Result<(), String> {
    t.construct_modal(
        f,
        [ImageRef::Null; 3],
        InitialText {
            title: b"Topic",
            body: b"Detail",
            button: b"Choose",
        },
        host,
    )
}
#[test]
fn modal_owns_descending_first_slot_and_retains_real_children() {
    let (mut t, mut f, mut host) = (tertiary(), fonts(), HostLog::default());
    assert_eq!(
        t.descriptors,
        (0..7).map(PanelId::Auction).collect::<Vec<_>>()
    );
    assert!(t.require_next(PanelId::Auction(5)).is_err());
    modal(&mut t, &mut f, &mut host).unwrap();
    let q = t.prompt.as_mut().unwrap();
    assert_eq!(q.owner.panel.group, Group::Tertiary);
    assert_eq!(
        q.owner.descriptor,
        DescriptorIdentity::Archive(PanelId::Auction(6))
    );
    assert_eq!(
        q.owner
            .panel
            .children
            .iter()
            .map(|c| c.kind)
            .collect::<Vec<_>>(),
        values::PROMPT_BUTTON_KEYS.map(WidgetKind::AuctionChild)
    );
    assert_eq!(
        q.owner.events,
        std::iter::once(typed_panel::ConstructionEvent::Bound)
            .chain(values::PROMPT_BUTTON_KEYS.map(typed_panel::ConstructionEvent::Child))
            .chain([
                typed_panel::ConstructionEvent::LayoutReturned,
                typed_panel::ConstructionEvent::Registered
            ])
            .collect::<Vec<_>>()
    );
    assert_eq!(t.group.links.head, Some(PanelId::Auction(6)));
    assert_eq!(t.group.links.tail, Some(PanelId::Auction(6)));
    for record in &q.records {
        assert_eq!(
            record.labels[0].text.group.row(0).unwrap(),
            f.map(b"Topic").unwrap()
        );
        assert_eq!(
            record.labels[1].text.group.row(0).unwrap(),
            f.map(b"Detail").unwrap()
        );
    }
    let pointers = q
        .buttons
        .iter()
        .map(|b| &**b as *const _)
        .collect::<Vec<_>>();
    q.show(&mut f, true, &mut host).unwrap();
    q.input_armed = true;
    let active = q.head.unwrap();
    q.records[active].button_count = 1;
    q.records[active].button_titles[0] = 17;
    q.records[active].callback = Some(77);
    q.records[active].context = 81;
    q.event(
        12,
        0,
        [false; 2],
        [false; 2],
        &mut t.group,
        &mut f,
        true,
        &mut host,
    )
    .unwrap();
    assert!(host.calls.iter().any(|c| c == "reply:77:0:81"));
    q.show(&mut f, false, &mut host).unwrap();
    t.group.selected = Some(q.owner.panel.children[0]);
    q.hide(&mut t.group, &mut f, false, &mut host).unwrap();
    assert_eq!(t.group.selected, None);
    q.reset().unwrap();
    assert!(q.head.is_none());
    assert_eq!(
        pointers,
        q.buttons
            .iter()
            .map(|b| &**b as *const _)
            .collect::<Vec<_>>()
    );
    assert!(modal(&mut t, &mut f, &mut host).is_err());
    assert!(t.require_complete().is_err());
}
#[test]
fn modal_failure_retains_partial_labels_and_closes_frontier() {
    let (mut t, mut f) = (tertiary(), fonts());
    let mut host = HostLog {
        fail_gap: Some(1),
        ..Default::default()
    };
    assert!(modal(&mut t, &mut f, &mut host).is_err());
    let q = t.prompt.as_ref().unwrap();
    assert_eq!(q.records[1].text_count, 2);
    assert_eq!(
        q.records[1].labels[1].text.group.row(0).unwrap(),
        f.map(b"Detail").unwrap()
    );
    assert!(q.buttons.is_empty());
    assert!(!q.owner.layout_complete());
    assert!(q.owner.require_registered().is_err());
    assert_eq!(t.group.links.len(), 0);
    assert!(t.failed());
    assert!(modal(&mut t, &mut f, &mut host).is_err());
}
#[test]
fn catalog_rejects_incomplete_and_wrong_slot_sources() {
    assert!(Tertiary::new(primitive::data(), Vec::new()).is_err());
    let model = primitive::model(2);
    assert!(Tertiary::new(primitive::data(), vec![model]).is_err());
}

pub(super) fn clock_input() -> super::primary_construction::clock_construction::Input {
    super::primary_construction::clock_construction::Input {
        images: (0..400).map(|i| (i, ImageRef::Null)).collect(),
        initial_text: b"Seed".to_vec(),
        empty: Vec::new(),
    }
}
pub(super) fn through_clock(t: &mut Tertiary, fonts: &mut Fonts) {
    modal(t, fonts, &mut HostLog::default()).unwrap();
    t.construct_clock(&clock_input(), fonts).unwrap();
}

pub(super) fn through_layout(t: &mut Tertiary, fonts: &mut Fonts) {
    through_clock(t, fonts);
    t.construct_layout(fonts).unwrap();
}

pub(super) fn through_map(t: &mut Tertiary, fonts: &mut Fonts) {
    through_layout(t, fonts);
    t.construct_map(fonts).unwrap();
}

pub(super) fn through_bid(t: &mut Tertiary, fonts: &mut Fonts) {
    through_map(t, fonts);
    t.construct_bid(&clock_input(), fonts).unwrap();
}

pub(super) fn through_timer(t: &mut Tertiary, fonts: &mut Fonts) {
    through_bid(t, fonts);
    t.construct_timer(fonts).unwrap();
}
