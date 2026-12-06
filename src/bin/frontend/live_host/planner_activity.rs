//! Construction G's finite activity consumer, without installing the native graph.
use super::*;
use openmt2001::build_panel::{Activity, ActivityQuote, ActivityRefresh};
use std::sync::{Mutex, Weak};

impl Host {
    pub fn watch_planner(&mut self, activity: Weak<Mutex<Activity>>) {
        self.planner_activity = Some(activity);
    }

    pub(super) fn refresh_planner(
        &mut self,
        session: &mut Session<'_>,
        assets: &CommandAssets<'_, '_>,
    ) -> Result<(), String> {
        let Some(activity) = &self.planner_activity else {
            return Ok(());
        };
        let Some(activity) = activity.upgrade() else {
            self.planner_activity = None;
            return Ok(());
        };
        // 0x43c090's global media gate is independent of ordinary local pause.
        let blocked = media_blocked(self.process_runtime.as_ref())?;
        let mut activity = activity.lock().map_err(|_| "Planner activity poisoned")?;
        sample(&mut activity, blocked, |category, request| {
            let mut context = openmt2001::build_panel::Context::from_session(session, category)?;
            without_preview_occupancy(&mut context, &session.world.buildings)?;
            let quote = if openmt2001::build_panel::controller_exits(
                context.category_record[0x6c],
                context.player_active,
            ) {
                // 0x4250c8 closes before evaluating any stale form.
                session.clear_build_preview(assets.image)?;
                None
            } else {
                request
                    .map(|request| quote(session, assets, request))
                    .transpose()?
            };
            Ok(ActivityRefresh {
                context,
                request: request.cloned(),
                quote,
            })
        });
        Ok(())
    }
}

/// The retained preview occupies real cells for AI/world queries. The form's
/// next drag must see those cells as free, as after G's 0x423490 leave/reset.
/// Clear only the snapshot; keep the world's reservation intact.
fn without_preview_occupancy(
    context: &mut openmt2001::build_panel::Context,
    records: &[[u8; 916]],
) -> Result<(), String> {
    let Some(preview) = records.get(openmt2001::building_pool::COUNT) else {
        return Ok(());
    };
    if openmt2001::construction_preview::category(preview)? == context.category {
        openmt2001::building_pool::fill_occupancy(
            (&mut context.category_record[0x9c..0xcd])
                .try_into()
                .unwrap(),
            std::array::from_fn(|index| i32::from(preview[4 + index])),
            0,
        )?;
    }
    Ok(())
}

pub(super) fn media_blocked(process: Option<&process_runtime::Handle>) -> Result<bool, String> {
    let Some(process) = process else {
        return Ok(false);
    };
    match process.byte(process_runtime::Byte::Media8fca98) {
        Ok(byte) => Ok(byte != 0),
        // Like the current pause-key route, the modern presentation has no
        // 0x4b94eb media probe. Its pending result must not stop normal play.
        Err(process_runtime::Error::MediaProbeUnavailable) => Ok(false),
        Err(error) => Err(error.to_string()),
    }
}

fn sample(
    activity: &mut Activity,
    media_blocked: bool,
    refresh: impl FnOnce(
        usize,
        Option<&openmt2001::build_panel::Request>,
    ) -> Result<ActivityRefresh, String>,
) {
    if activity.admitted && !media_blocked {
        activity.refresh = Some(refresh(activity.category, activity.request.as_ref()));
    }
}

/// 0x424823..0x4248ae only re-quotes the retained volume/type/business/quality.
/// Do not use plan_build: that revalidates entry permissions and removes and
/// reserves preview geometry. Selling or filling a lot is not G's exit test.
fn quote(
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
    request: &openmt2001::build_panel::Request,
) -> Result<ActivityQuote, String> {
    let player = session
        .roster
        .manager
        .players
        .iter()
        .position(|player| player.reference == session.roster.status.current_player)
        .ok_or("Planner activity current player missing")?;
    let mut command = openmt2001::construction::Command {
        category: request.category as i8,
        rectangle: [
            request.origin[0],
            request.origin[1],
            request.origin[0] + request.size[0] - 1,
            request.origin[1] + request.size[1] - 1,
        ]
        .map(|v| v as i8),
        height: request.height as i8,
        kind: request.kind,
        business: request.business,
        variation: request.packed_model,
        quality: request.quality as i8,
        owner: session.roster.manager.players[player].bytes[0x1bc].wrapping_add(1) as i8,
        components: [0.; 4],
    };
    let hour = session.world.clock.hour();
    let total = openmt2001::live_commands::quote(
        &mut command,
        &mut session.world.city,
        &session.roster,
        assets.image,
        hour,
    )? as f32;
    let allowance = assets
        .image
        .game_data()?
        .get(openmt2001::game_data::economy::CONSTRUCTION_ALLOWANCE)
        .map_err(|error| error.to_string())?
        .amount;
    Ok(ActivityQuote {
        total,
        affordable: openmt2001::construction::affordable(
            session.world.ledgers.players[player].cash,
            allowance,
            total,
            false,
        ),
        components: command.components,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use openmt2001::{build_panel::Context, business_pool::BusinessCatalog};

    fn context(busy: u8, active: bool) -> Context {
        let mut category_record = [0; 0x17c];
        category_record[0x6c] = busy;
        Context {
            category: 0,
            category_record,
            catalog: BusinessCatalog::from_rows(
                [[0; openmt2001::business_pool::BUSINESS_INFO_SIZE]; 45],
            ),
            products: [[[0; 2]; 6]; 45],
            commodities: [[0; 0x1c]; 32],
            current_owner: 1,
            player_active: active,
            category_owners: [0; 52],
            players: vec![],
            era: 0,
        }
    }

    #[test]
    fn planner_activity_samples_only_on_registered_tick_and_not_logic_pause() {
        let mut activity = Activity {
            admitted: true,
            ..Default::default()
        };
        let mut tasks = openmt2001::timers::startup_tasks([0; 20]);
        tasks.retain(|task| u32::from_le_bytes(task[16..20].try_into().unwrap()) == 0x4baa10);
        let mut price = 100.;
        let mut busy = 0;
        let mut dispatch = |elapsed, activity: &mut Activity, price, busy| {
            openmt2001::timers::dispatch(&mut tasks, elapsed, |_, address, _| {
                assert_eq!(address, 0x4baa10);
                sample(activity, false, |_, _| {
                    Ok(ActivityRefresh {
                        context: context(busy, true),
                        request: None,
                        quote: Some(ActivityQuote {
                            total: price,
                            affordable: true,
                            components: [0.; 4],
                        }),
                    })
                });
                Ok(())
            })
            .unwrap();
        };
        dispatch(1999, &mut activity, price, busy);
        assert!(activity.refresh.is_none());
        dispatch(1, &mut activity, price, busy);
        assert_eq!(
            activity
                .refresh
                .as_ref()
                .unwrap()
                .as_ref()
                .unwrap()
                .quote
                .as_ref()
                .unwrap()
                .total,
            100.
        );
        price = 200.;
        busy = 1;
        dispatch(1999, &mut activity, price, busy);
        let sample = activity.refresh.as_ref().unwrap().as_ref().unwrap();
        assert_eq!(sample.quote.as_ref().unwrap().total, 100.);
        assert!(!openmt2001::build_panel::controller_exits(
            sample.context.category_record[0x6c],
            sample.context.player_active
        ));
        dispatch(1, &mut activity, price, busy);
        let sample = activity.refresh.as_ref().unwrap().as_ref().unwrap();
        assert_eq!(sample.quote.as_ref().unwrap().total, 200.);
        assert!(openmt2001::build_panel::controller_exits(
            sample.context.category_record[0x6c],
            sample.context.player_active
        ));
    }

    #[test]
    fn planner_activity_snapshot_does_not_block_redragging_its_own_preview() {
        let mut context = context(0, true);
        let mut records = vec![[0; 916]; openmt2001::building_pool::COUNT + 1];
        let preview = records.last_mut().unwrap();
        preview[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        preview[4..8].copy_from_slice(&[0, 0, 1, 1]);
        preview[0x40..0x44].copy_from_slice(&0x617628u32.to_le_bytes());
        openmt2001::building_pool::fill_occupancy(
            (&mut context.category_record[0x9c..0xcd])
                .try_into()
                .unwrap(),
            [0, 0, 1, 1],
            2,
        )
        .unwrap();
        context.category_record[0x9c + 48] = 3;
        let world = context.clone();
        without_preview_occupancy(&mut context, &records).unwrap();
        assert!(openmt2001::building_pool::can_place(
            context.category_record[0x9c..0xcd].try_into().unwrap(),
            [0, 0, 1, 1]
        ));
        assert_eq!(
            context.category_record[0x9c + 48],
            3,
            "other occupancy stays live"
        );
        assert_eq!(
            world.category_record[0x9c], 2,
            "world reservation is unchanged"
        );
    }

    #[test]
    fn planner_activity_uses_known_media_byte_and_allows_unprobed_modern_host() {
        let process = process_runtime::test_fixture();
        assert!(!media_blocked(Some(&process)).unwrap());
        process
            .validate_media(process_runtime::MediaSite::Startup4b94eb, || {
                Ok(process_runtime::MediaOutcome::OriginalBypass)
            })
            .unwrap();
        assert!(media_blocked(Some(&process)).unwrap());
        process
            .validate_media(process_runtime::MediaSite::Startup4b94eb, || {
                Ok(process_runtime::MediaOutcome::Valid)
            })
            .unwrap();
        assert!(!media_blocked(Some(&process)).unwrap());
    }

    #[test]
    fn hidden_closed_and_media_blocked_planners_are_untouched() {
        for (admitted, blocked) in [(false, false), (false, true), (true, true)] {
            let mut activity = Activity {
                admitted,
                ..Default::default()
            };
            sample(&mut activity, blocked, |_, _| {
                panic!("unadmitted activity sampled world")
            });
            assert!(activity.refresh.is_none());
        }
        let activity = std::sync::Arc::new(Mutex::new(Activity::default()));
        let mut host = Host::new([0.; 3]);
        host.watch_planner(std::sync::Arc::downgrade(&activity));
        drop(activity);
        assert!(host.planner_activity.as_ref().unwrap().upgrade().is_none());
    }
}
