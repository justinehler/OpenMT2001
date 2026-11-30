//! Human property offer controls shared by local saves and connected scripts.
use super::actions::Outcome;
use crate::fresh_city::{CommandAssets, Session};
use openmt2001::{property_offer::Panel, session::property::Inspection};

#[derive(Clone, Copy)]
pub(super) enum Owner {
    City,
    Other,
    Ours,
}
pub(super) enum Control {
    Inspect { panel: Panel, initialize: bool },
    Submit(Panel),
}

fn step_amount(panel: &mut Panel, target: f32) -> bool {
    if panel.amount_visible == 0 || panel.amount == target {
        return false;
    }
    let increase = panel.amount < target;
    let delta = if increase { panel.step } else { -panel.step };
    let next = (panel.amount + delta).max(panel.minimum).min(panel.maximum);
    if next == panel.amount || (increase && next > target) || (!increase && next < target) {
        return false;
    }
    panel.amount = next;
    true
}

pub(super) fn apply(
    session: &mut Session<'_>,
    category: u32,
    amount: Option<u32>,
    expected: Owner,
    mut control: impl FnMut(&mut Session<'_>, Control) -> Result<Inspection, String>,
) -> Result<Outcome, String> {
    let owner = session.world.categories[category as usize][5];
    let local = super::business_actions::local_owner(session)?;
    let allowed = match expected {
        Owner::City => owner == 0,
        Owner::Other => owner != 0 && owner != local,
        Owner::Ours => owner == local,
    };
    if !allowed {
        return Ok(Outcome::Refused(format!(
            "block {category} owner {owner} does not permit this property action"
        )));
    }
    let pending_before = session.world.categories[category as usize][0x6c];
    let inspection = match control(
        session,
        Control::Inspect {
            panel: Panel::default(),
            initialize: true,
        },
    ) {
        Ok(inspection) => inspection,
        Err(error) => return Ok(Outcome::Refused(format!("panel: {error}"))),
    };
    let mut panel = inspection.panel;
    if panel.visible == 0 || panel.action_visible == 0 {
        return Ok(Outcome::Refused(
            "the property panel shows no offer action".into(),
        ));
    }
    if let Some(amount) = amount {
        for _ in 0..10_000 {
            if !step_amount(&mut panel, amount as f32) {
                break;
            }
            panel = match control(
                session,
                Control::Inspect {
                    panel,
                    initialize: false,
                },
            ) {
                Ok(inspection) => inspection.panel,
                Err(error) => return Ok(Outcome::Refused(format!("panel: {error}"))),
            };
        }
    }
    let offered = panel.amount;
    match control(session, Control::Submit(panel)) {
        Ok(result) if result.submitted => {
            let mut detail = format!(
                "offer {offered} on block {category}, owner_before={owner}, pending_before={pending_before}, pending_after={}",
                session.world.categories[category as usize][0x6c]
            );
            for (_, due, admission, _, command) in session.live_commands.snapshot()? {
                if let openmt2001::live_commands::Command::Auction { descriptor } = command {
                    let kind = u32::from_le_bytes(descriptor[4..8].try_into().unwrap());
                    let target = match kind {
                        29 => u32::from_le_bytes(descriptor[20..24].try_into().unwrap()),
                        22 => u32::from(u16::from_le_bytes(descriptor[24..26].try_into().unwrap())),
                        _ => continue,
                    };
                    if target == category {
                        detail.push_str(&format!(", command_kind={kind}, queue_due_total={due}, admission_due_total={admission}"));
                    }
                }
            }
            Ok(Outcome::Applied(detail))
        }
        Ok(_) => Ok(Outcome::Refused(format!(
            "offer {offered} on block {category} was not admitted"
        ))),
        Err(error) => Ok(Outcome::Refused(error)),
    }
}

pub(super) fn local(
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
    category: u32,
    amount: Option<u32>,
    owner: Owner,
) -> Result<Outcome, String> {
    apply(session, category, amount, owner, |session, control| {
        let auction = session.world.auction.controller.reference != 0
            && (session.world.auction.controller.record[0x7c] != 0
                || session.world.auction.controller.record[0x7d] != 0);
        let (panel, initialize, submit) = match control {
            Control::Inspect { panel, initialize } => (panel, initialize, false),
            Control::Submit(panel) => (panel, false, true),
        };
        let inspection =
            session.inspect_property_offer_display(category, panel, initialize, auction, assets)?;
        if !submit || inspection.panel.action_visible == 0 {
            return Ok(inspection);
        }
        session.submit_property_offer_panel(category, inspection.panel, assets, |event| {
            use openmt2001::{live_commands::Event, property_offer::Call};
            match event {
                Event::PropertyOffer(Call::Ui { .. } | Call::RefreshProperty)
                | Event::PlayerMessageRoute {
                    route: openmt2001::player_messages::Route::PropertyRefresh { .. },
                    ..
                } => Ok(()),
                other => Err(format!("unresolved local property presentation {other:?}")),
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn city_offer_routes_to_delayed_auction_admission() {
        use openmt2001::{player_manager::Player, player_messages, property_offer};
        let categories = [[0; 380]; 52];
        let args = openmt2001::ai_messages::offers::producers::property(
            0x48a640,
            0,
            30,
            20000f32.to_bits(),
            u32::MAX,
            &categories,
        )
        .unwrap();
        assert_eq!(args, [-1, 0, 35, 30, 20000, -1, 0, -999]);
        let mut players = vec![Player {
            reference: 7,
            bytes: vec![0; 548],
            auxiliaries: vec![],
        }];
        let mut context = player_messages::Context {
            arena: player_messages::Arena { next: 0x10000000 },
            current_player: 7,
            network: [false; 2],
            prior: [0; 48],
        };
        let mut queue = openmt2001::local_commands::Queue::default();
        assert!(
            property_offer::route(args, 4, &mut players, &mut context, |event| {
                match event {
                    property_offer::Dispatch::Queue { descriptor, size } => {
                        assert_eq!(size, 52);
                        queue.submit(descriptor, 10000, true, |_| {
                            panic!("offer applied during submission")
                        })?;
                    }
                    other => panic!("unexpected city offer route {other:?}"),
                }
                Ok(())
            })
            .unwrap()
        );
        let mut seen = vec![];
        for tick in [10001, 10024, 10025] {
            queue
                .drain(&mut [tick, tick], |packet| {
                    let word = |at| u32::from_le_bytes(packet[at..at + 4].try_into().unwrap());
                    seen.push((tick, word(4), word(20), word(24), word(28)));
                    Ok(())
                })
                .unwrap();
        }
        assert_eq!(seen, [(10025, 29, 30, 0, 20000)]);
    }

    #[test]
    fn amount_clicks_keep_range_and_do_not_invent_unreachable_prices() {
        let mut panel = Panel {
            amount: 2500.,
            minimum: 2500.,
            maximum: 3000.,
            step: 100.,
            amount_visible: 1,
            ..Default::default()
        };
        assert!(!step_amount(&mut panel, 2000.));
        assert!(step_amount(&mut panel, 2750.));
        assert!(step_amount(&mut panel, 2750.));
        assert!(!step_amount(&mut panel, 2750.));
        assert_eq!(panel.amount, 2700.);
        while step_amount(&mut panel, 4000.) {}
        assert_eq!(panel.amount, 3000.);
        panel.amount_visible = 0;
        assert!(!step_amount(&mut panel, 2500.));
    }
}
