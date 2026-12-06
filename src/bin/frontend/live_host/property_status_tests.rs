//! Production auction mutations -> Host status projection -> selected panel.
use openmt_frontend::utility_report::View;
use openmt2001::{
    ai_messages::offers::auction::{admission, closure},
    property_status,
};

fn refresh(view: &mut View, categories: &[[u8; 380]]) {
    // The same projection Host::status sends to Intro::draw_inspection.
    view.apply_property_status(&property_status::locked_categories(categories));
}

#[test]
fn auction_property_status_admission_rejection_selection_and_cleanup() {
    for sold in [false, true] {
        let mut categories = [[0; 380]; 52];
        let mut controller = admission::Controller::default();
        let mut presentation = admission::Presentation::default();
        let mut view = View::default();
        view.select(Some(4));
        refresh(&mut view, &categories);
        assert_eq!(view.selection_caption(), None);
        view.open_property_offer(4);
        assert!(view.property_offer_open());
        view.dirty = false;
        let mut notified = Vec::new();
        {
            let mut world = admission::World {
                controller: &mut controller,
                categories: &mut categories,
                active: &[1, 1],
                presentation: &mut presentation,
                current_slot: 0,
                tutorial: false,
                network: [false; 2],
                command_prior: [0; 20],
            };
            assert!(
                admission::admit(4, 0, 100, &mut world, |call, world| {
                    if let admission::Call::CategoryStatus(category) = call {
                        notified.push(category);
                        refresh(&mut view, world.categories);
                    }
                    Ok(())
                })
                .unwrap()
            );
            assert_eq!(notified, [4]);
            assert_eq!(view.selection_caption(), Some(1407));
            assert!(view.dirty, "admission must rebuild the retained panel");
            assert!(!view.property_offer_open());
            assert!(view.take_property_request().is_none());
            // A second local request releases its own reservation but neither
            // replaces the controller nor calls the accepted-status callback.
            world.categories[7][0x6c] = 1;
            assert!(
                !admission::admit(7, 0, 200, &mut world, |_, _| {
                    panic!("rejected overlapping auction called presentation")
                })
                .unwrap()
            );
            refresh(&mut view, world.categories);
            assert_eq!(view.selection_caption(), Some(1407));
            assert_eq!(world.categories[7][0x6c], 0);
            assert_eq!(
                u32::from_le_bytes(world.controller.record[4..8].try_into().unwrap()),
                4
            );
        }
        // Selection is a compact UI index elsewhere; this API takes the
        // native property ID, as Intro does after looking up Block.id.
        // The notice is not tied to the locked block: another block shows it
        // too while the auction is pending, and nothing without a selection.
        view.select(Some(7));
        refresh(&mut view, &categories);
        assert_eq!(view.selection_caption(), Some(1407));
        view.select(None);
        refresh(&mut view, &categories);
        assert_eq!(view.selection_caption(), None);
        view.select(Some(4));
        refresh(&mut view, &categories);
        assert_eq!(view.selection_caption(), Some(1407));
        // Exact equality, including nonzero values used by other reservations.
        for flag in [2, 255, 0, 1] {
            categories[4][0x6c] = flag;
            refresh(&mut view, &categories);
            assert_eq!(view.selection_caption(), (flag == 1).then_some(1407));
        }
        controller.record[0x70] = u8::from(!sold);
        controller.record[0x60..0x64].copy_from_slice(&1u32.to_le_bytes());
        let mut kinds = vec![1, 2];
        let mut row_text = [0; 7];
        let mut bid_text = [0; 7];
        let mut transfer_owner = None;
        view.dirty = false;
        closure::finish(
            &mut closure::World {
                controller: &mut controller,
                categories: &mut categories,
                presentation: &mut presentation,
                player_kinds: &mut kinds,
                network: [false; 2],
                command_prior: [0; 28],
                row_text: &mut row_text,
                bid_text: &mut bid_text,
            },
            |call, world| {
                match call {
                    closure::Call::CategoryStatus(category) => {
                        notified.push(category);
                        refresh(&mut view, world.categories);
                        assert_eq!(view.selection_caption(), None);
                        assert!(view.dirty, "cleanup must rebuild the retained panel");
                    }
                    closure::Call::QueueTransfer(descriptor) => {
                        transfer_owner = Some(descriptor[26])
                    }
                    _ => (),
                }
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(notified, [4, 4]);
        assert_eq!(transfer_owner, Some(if sold { 2 } else { 0 }));
        assert_eq!(controller.active_count, 0);
        refresh(&mut view, &categories);
        assert_eq!(view.selection_caption(), None);
        assert!(property_status::locked_categories(&categories).is_empty());
    }
}

#[test]
fn pending_auction_notice_replaces_the_offer_of_every_block() {
    let mut categories = [[0; 380]; 52];
    let mut view = View::default();
    view.select(Some(7));
    view.open_property_offer(7);
    assert!(view.property_offer_open());
    // A request or auction is pending on another block (this player's own
    // request, or a rival's): block 7 shows the notice and has no offer.
    categories[4][0x6c] = 1;
    refresh(&mut view, &categories);
    assert_eq!(view.selection_caption(), Some(1407));
    assert!(!view.property_offer_open());
    // Selecting a further block keeps the notice up until the auction ends.
    view.select(Some(9));
    refresh(&mut view, &categories);
    assert_eq!(view.selection_caption(), Some(1407));
    categories[4][0x6c] = 0;
    refresh(&mut view, &categories);
    assert_eq!(view.selection_caption(), None);
}

#[test]
fn offer_price_restarts_at_the_guide_price_for_every_selected_block() {
    use openmt2001::{property_offer::Panel, session::property::Inspection};
    let answer = |view: &mut View, category: u32, guide: f32| {
        let panel = Panel {
            visible: 1,
            amount: guide,
            minimum: guide,
            maximum: 100000.,
            step: 100.,
            amount_visible: 1,
            action_visible: 1,
            ..Default::default()
        };
        view.apply_property_inspection(
            category,
            Ok(Inspection {
                category,
                owned: false,
                panel,
                submitted: false,
            }),
        );
    };
    let mut view = View::default();
    view.select(Some(4));
    view.open_property_offer(4);
    assert!(view.take_property_request().unwrap().initialize_amount);
    answer(&mut view, 4, 1300.);
    // Selecting another block while the lease controls are open asks for its
    // guide price rather than carrying the raised offer over.
    view.select(Some(7));
    assert!(view.take_property_request().unwrap().initialize_amount);
    answer(&mut view, 7, 1500.);
    view.select(Some(4));
    assert!(view.take_property_request().unwrap().initialize_amount);
}
