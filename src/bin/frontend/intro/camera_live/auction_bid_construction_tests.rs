use super::super::tests::{clock_input, fonts, tertiary, through_map};
use super::*;
use crate::intro::camera_live::ui_graph::WidgetKind;
use openmt2001::auction_labels::{Bounds, Label};
struct Services {
    bidder: Bidder,
    player: u8,
    remaining: i32,
    log: Vec<String>,
    fail_timer: bool,
    affordable: bool,
    after_afford: Option<u32>,
}
impl Default for Services {
    fn default() -> Self {
        Self {
            bidder: Bidder {
                current: 4,
                winner: u32::MAX,
                price: 307,
                passed: 0,
                withdrawn: 0,
            },
            player: 4,
            remaining: 91,
            log: Vec::new(),
            fail_timer: false,
            affordable: true,
            after_afford: None,
        }
    }
}
impl Host for Services {
    fn participant_bid(&mut self, _slot: usize) -> Result<i32, String> {
        Ok(113)
    }

    fn controller(&mut self) -> Result<Bidder, String> {
        Ok(self.bidder)
    }
    fn player(&mut self) -> Result<u8, String> {
        Ok(self.player)
    }
    fn tutorial_state(&mut self) -> Result<u8, String> {
        Ok(0)
    }
    fn timer_remaining(&mut self) -> Result<i32, String> {
        Ok(self.remaining)
    }
    fn set_timer_remaining(&mut self, ticks: u32) -> Result<(), String> {
        self.log.push(format!("remaining:{ticks}"));
        self.remaining = ticks as i32;
        Ok(())
    }
    fn timer_visible(&mut self, shown: bool) -> Result<(), String> {
        self.log.push(format!("timer:{shown}"));
        if self.fail_timer {
            Err("invented timer refusal".into())
        } else {
            Ok(())
        }
    }
    fn affordable(&mut self, amount: f32) -> Result<bool, String> {
        self.log.push(format!("afford:{amount}"));
        if let Some(price) = self.after_afford {
            self.bidder.price = price;
        }
        Ok(self.affordable)
    }
    fn action(&mut self, command: Command) -> Result<(), String> {
        self.log.push(format!(
            "command:{}:{}:{}",
            command.action, command.participant, command.amount
        ));
        if command.action == 2 {
            self.bidder.withdrawn = 1;
        }
        Ok(())
    }
    fn tutorial(&mut self, event: u32) -> Result<(), String> {
        self.log.push(format!("tutorial:{event}"));
        Ok(())
    }
    fn price_caption(&mut self, price: u32) -> Result<Vec<u8>, String> {
        Ok(format!("Value {price}").into_bytes())
    }
    fn increment_caption(&mut self, amount: u32) -> Result<Vec<u8>, String> {
        Ok(format!("Add {amount}").into_bytes())
    }
    fn money(&mut self, amount: i32) -> Result<Vec<u8>, String> {
        Ok(format!("Q{amount}").into_bytes())
    }
    fn participant_count(&mut self) -> Result<usize, String> {
        Ok(1)
    }
    fn participant(&mut self, _slot: usize) -> Result<Participant, String> {
        Ok(Participant {
            name: b"Lumen".to_vec(),
            character: 2,
            seated: true,
            label: Label {
                status: StatusText::Language(17),
                status_font: 0,
                cash: 73,
                cash_color: 9,
            },
            high_bidder: false,
            winner: false,
        })
    }
}
#[test]
fn bid_retains_constructor_order_and_fifth_registration() {
    let (mut t, mut f) = (tertiary(), fonts());
    assert!(t.construct_bid(&clock_input(), &mut f).is_err());
    through_map(&mut t, &mut f);
    t.construct_bid(&clock_input(), &mut f).unwrap();
    assert_eq!(t.group.links.head, Some(PanelId::Auction(2)));
    assert_eq!(t.group.links.len(), 5);
    let q = t.bid.as_mut().unwrap();
    assert_eq!(
        q.owner.descriptor,
        DescriptorIdentity::Archive(PanelId::Auction(2))
    );
    let expected = [Event::EmbeddedPrice, Event::EmbeddedNotice]
        .into_iter()
        .chain((0..values::AUCTION_PARTICIPANTS).map(Event::EmbeddedStatus))
        .chain((0..values::AUCTION_PARTICIPANTS).map(Event::EmbeddedName))
        .chain((0..values::AUCTION_PARTICIPANTS).map(Event::EmbeddedCash))
        .chain([Event::Price, Event::Notice])
        .chain((0..values::AUCTION_BID_IMAGES.len()).map(|i| Event::Button(i as u32)))
        .collect::<Vec<_>>();
    assert_eq!(q.events, expected);
    assert_eq!(
        q.owner
            .panel
            .children
            .iter()
            .map(|c| c.kind)
            .collect::<Vec<_>>(),
        (0..values::AUCTION_BID_IMAGES.len())
            .map(|i| WidgetKind::AuctionChild(i as u32))
            .collect::<Vec<_>>()
    );
    assert_eq!(q.price.text.group.row(0).unwrap(), [1]);
    assert_eq!(q.notice.text.group.row(0).unwrap(), [1]);
    assert_eq!(
        q.buttons[0].visual.caption.group.row(0).unwrap(),
        f.map(b"Seed").unwrap()
    );
    assert_eq!(q.buttons[3].visual.caption.group.row(0).unwrap(), [1]);
    assert_eq!(
        q.details_bounds[2] - q.details_bounds[0],
        values::AUCTION_BID_DETAILS_WIDTH
    );
    assert!(
        q.names
            .iter()
            .chain(&q.cash)
            .chain(&q.status)
            .all(|l| l.text.group.count == 0)
    );
    let pointers = q
        .buttons
        .iter()
        .map(|b| &**b as *const _)
        .collect::<Vec<_>>();
    let mut host = Services::default();
    q.show(true).unwrap();
    assert!(!q.buttons[values::AUCTION_DETAILS_KEY].shown);
    q.owner.panel.moving = 0;
    q.event(12, values::AUCTION_DETAILS_KEY as u32, &mut f, &mut host)
        .unwrap();
    assert!(q.details);
    q.reset(&mut f, &mut host).unwrap();
    assert!(!q.details);
    assert_eq!(
        q.buttons[0].visual.caption.group.row(0).unwrap(),
        f.map(
            format!(
                "Add {}",
                openmt2001::gameplay_values::economy::AUCTION_BID_INCREMENTS[0]
            )
            .as_bytes()
        )
        .unwrap()
    );
    t.group.selected = Some(q.owner.panel.children[0]);
    q.hide(&mut t.group).unwrap();
    assert_eq!(t.group.selected, None);
    assert_eq!(
        pointers,
        q.buttons
            .iter()
            .map(|b| &**b as *const _)
            .collect::<Vec<_>>()
    );
    assert!(t.construct_bid(&clock_input(), &mut f).is_err());
    assert!(t.require_complete().is_err());
}
#[test]
fn bid_tick_actions_and_participant_refresh_use_same_owners() {
    let (mut t, mut f) = (tertiary(), fonts());
    through_map(&mut t, &mut f);
    t.construct_bid(&clock_input(), &mut f).unwrap();
    let q = t.bid.as_mut().unwrap();
    let mut host = Services::default();
    q.event(1, 0, &mut f, &mut host).unwrap();
    assert!(host.log.is_empty());
    q.show(false).unwrap();
    q.owner.panel.moving = 0;
    q.event(1, 0, &mut f, &mut host).unwrap();
    assert_eq!(
        q.price.text.group.row(0).unwrap(),
        f.map(b"Value 307").unwrap()
    );
    assert!(q.buttons.iter().all(|b| b.shown));
    assert_eq!(
        host.log,
        vec![
            "timer:true".to_string(),
            format!("tutorial:{}", values::AUCTION_TUTORIAL_ENABLE)
        ]
    );
    host.log.clear();
    q.event(12, 0, &mut f, &mut host).unwrap();
    let amount =
        host.bidder.price + openmt2001::gameplay_values::economy::AUCTION_BID_INCREMENTS[0];
    assert_eq!(
        host.log,
        vec![
            format!("afford:{amount}"),
            format!("command:0:4:{amount}"),
            format!("remaining:{}", values::AUCTION_TURN_TICKS),
            "timer:false".into(),
            format!("tutorial:{}", values::AUCTION_TUTORIAL_BID_BASE)
        ]
    );
    assert!(
        q.buttons[..values::AUCTION_DETAILS_KEY]
            .iter()
            .all(|b| !b.shown)
    );
    q.participant_geometry(&[Bounds {
        background: [1., 2., 83., 47.],
        name_cash: [1., 2., 83., 23.],
        status: [1., 27., 83., 19.],
    }])
    .unwrap();
    q.event(11, 0, &mut f, &mut host).unwrap();
    assert_eq!(
        q.names[0].text.group.row(0).unwrap(),
        f.map(b"Lumen").unwrap()
    );
    assert_eq!(q.cash[0].text.group.row(0).unwrap(), f.map(b"Q73").unwrap());
    assert_eq!(q.cash[0].text.colors[0], 9);
    assert_eq!(q.status[0].text.group.row(0).unwrap(), [1]);
    host.log.clear();
    host.remaining = 0;
    q.event(1, 0, &mut f, &mut host).unwrap();
    assert_eq!(
        host.log,
        vec![
            format!("remaining:{}", values::AUCTION_TURN_TICKS),
            "command:2:4:0".into(),
            "timer:false".into()
        ]
    );
}
#[test]
fn bid_failures_retain_first_control_or_reached_callback_effects() {
    let (mut t, mut f) = (tertiary(), fonts());
    through_map(&mut t, &mut f);
    let mut input = clock_input();
    input.images.remove(&values::AUCTION_BID_IMAGES[0][0]);
    assert!(t.construct_bid(&input, &mut f).is_err());
    let q = t.bid.as_ref().unwrap();
    assert_eq!(q.buttons.len(), 1);
    assert_eq!(q.notice.text.group.row(0).unwrap(), [1]);
    assert!(!q.owner.layout_complete());
    assert_eq!(t.group.links.len(), 4);
    assert!(t.failed());
    let (mut t, mut f) = (tertiary(), fonts());
    through_map(&mut t, &mut f);
    t.construct_bid(&clock_input(), &mut f).unwrap();
    let q = t.bid.as_mut().unwrap();
    q.show(false).unwrap();
    q.owner.panel.moving = 0;
    let mut host = Services {
        fail_timer: true,
        ..Default::default()
    };
    assert!(q.event(1, 0, &mut f, &mut host).is_err());
    assert!(
        q.buttons[..values::AUCTION_DETAILS_KEY]
            .iter()
            .all(|b| b.shown)
    );
    assert_eq!(q.notice_count, 0);
    let log = host.log.clone();
    assert!(q.event(1, 0, &mut f, &mut host).is_err());
    assert_eq!(host.log, log);
    assert!(q.reset(&mut f, &mut host).is_err());
}

#[test]
fn bid_rereads_price_after_affordability_and_keeps_refusal_tutorial_order() {
    let (mut t, mut f) = (tertiary(), fonts());
    through_map(&mut t, &mut f);
    t.construct_bid(&clock_input(), &mut f).unwrap();
    let q = t.bid.as_mut().unwrap();
    q.show(false).unwrap();
    q.owner.panel.moving = 0;
    let mut host = Services {
        after_afford: Some(413),
        ..Default::default()
    };
    let increment = openmt2001::gameplay_values::economy::AUCTION_BID_INCREMENTS[0];
    q.event(12, 0, &mut f, &mut host).unwrap();
    assert_eq!(host.log[0], format!("afford:{}", 307 + increment));
    assert_eq!(host.log[1], format!("command:0:4:{}", 413 + increment));
    host.log.clear();
    host.affordable = false;
    q.event(12, 0, &mut f, &mut host).unwrap();
    assert_eq!(
        host.log,
        vec![
            format!("afford:{}", 413 + increment),
            format!("tutorial:{}", values::AUCTION_TUTORIAL_BID_BASE)
        ]
    );
}

#[test]
fn bid_geometry_failure_retains_prior_bounds_and_closes_refresh() {
    let (mut t, mut f) = (tertiary(), fonts());
    through_map(&mut t, &mut f);
    t.construct_bid(&clock_input(), &mut f).unwrap();
    let q = t.bid.as_mut().unwrap();
    let bounds = Bounds {
        background: [0.; 4],
        name_cash: [3., 7., 83., 29.],
        status: [5., f32::NAN, 81., 17.],
    };
    assert!(q.participant_geometry(&[bounds]).is_err());
    assert_eq!(q.names[0].text.bounds, [3., 7., 86., 36.]);
    assert_eq!(q.cash[0].text.bounds, [3., 7., 86., 36.]);
    assert!(q.status[0].text.bounds[1].is_nan());
    assert!(q.participant_geometry(&[]).is_err());
    assert!(q.reset(&mut f, &mut Services::default()).is_err());
}
