
use super::{business_view, live_host};
use openmt2001::{business_sale, business_takeover, live_commands, session::tick::Event};

#[test]
fn sale_and_takeover_reset_only_the_selected_building_after_application() {
    for command in [
        live_commands::Event::BusinessSale(business_sale::Call::BuildingPanel(17)),
        live_commands::Event::BusinessTakeover(business_takeover::Call::BuildingPanel(17)),
    ] {
        let building = live_host::business_trade_panel_building(&Event::Command(command)).unwrap();
        for selected in [None, Some(16), Some(17)] {
            for mode in [0, 2, 3, 4] {
                let (reply, pending) = std::sync::mpsc::channel();
                let mut view = business_view::View::default();
                view.building = selected;
                view.mode = mode;
                view.info = 1;
                view.detail = 2;
                view.selected = Some(3);
                view.pending = Some(pending);
                view.trade_completed(building);
                assert_eq!(view.building, selected);
                assert_eq!(view.detail, 2);
                if selected == Some(17) {
                    assert_eq!(view.mode, if mode == 2 { 0 } else { mode });
                    assert_eq!(view.info, 0);
                    assert_eq!(view.selected, None);
                    assert!(view.refresh);
                    assert!(view.pending.is_none());
                } else {
                    assert_eq!(view.mode, mode);
                    assert_eq!(view.info, 1);
                    assert_eq!(view.selected, Some(3));
                    assert!(!view.refresh);
                    assert!(view.pending.is_some());
                }
                drop(reply);
            }
        }
    }
    for command in [
        live_commands::Event::BusinessSale(business_sale::Call::RefreshInterface),
        live_commands::Event::BusinessTakeover(business_takeover::Call::RefreshInterface),
    ] {
        assert_eq!(
            live_host::business_trade_panel_building(&Event::Command(command)),
            None
        );
    }
}
