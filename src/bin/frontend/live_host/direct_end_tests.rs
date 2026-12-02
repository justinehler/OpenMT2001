use super::*;
use level_script::Hooks as _;
use openmt2001::level_catalog::{Labels, Registration};

struct Scratch(std::path::PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = openmt2001::fixtures::scratch("DIRECT_END").join(format!(
            "direct-end-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}
fn catalog(id: i32) -> Catalog {
    let mut catalog = Catalog::default();
    for id in [id, id + 1, 200010] {
        catalog
            .register(
                Registration {
                    id,
                    directory: b"test".to_vec(),
                    labels: Labels::Literal {
                        title: vec![],
                        description: vec![],
                    },
                    checksum: 0,
                },
                false,
                true,
            )
            .unwrap();
    }
    catalog.selected = Some(0);
    catalog.difficulty = 2;
    catalog
}
/// Actual Lua End coercion, retained command queue and Host End consumer.
/// Unrelated world geometry is unnecessary for these progression/menu cases.
fn command(host: &mut Host, source: &str) {
    let mut vm = openmt2001::lua4::Runtime::new().unwrap();
    vm.register_coerced("C_ResultEnd", 707, "E").unwrap();
    vm.execute("Game table", b"Game={}", &mut |_, _| Ok(None))
        .unwrap();
    vm.alias_function("Game", "End", "C_ResultEnd").unwrap();
    let mut hooks = openmt2001::session::Hooks::new();
    vm.execute("direct End", source.as_bytes(), &mut |id, args| {
        assert_eq!(id, 707);
        hooks.command(level_script::Command::ResultEnd, args)?;
        Ok(None)
    })
    .unwrap();
    for (command, args) in &hooks.commands {
        assert!(matches!(command, level_script::Command::ResultEnd));
        host.observe_direct_end(args);
    }
}
fn stats() -> openmt2001::stats_panel::State {
    openmt2001::stats_panel::State::show(0, false, 2).unwrap()
}

#[test]
fn direct_end_routes_each_offline_origin_and_counts_only_completed_attempts() {
    for (id, option, target) in crate::scenarios::TUTORIALS
        .into_iter()
        .map(|tutorial| (tutorial.id as i32, 0, ResultMenu::Tutorials))
        .chain([
            (200001, 0, ResultMenu::Scenarios),
            (500001, 3, ResultMenu::Main), // actual offline Custom start option
            (400001, 1, ResultMenu::Main), // offline Skirmish
            (500001, 0, ResultMenu::Custom), // native mode-0 Custom branch
        ])
    {
        for completed in [false, true] {
            let scratch = Scratch::new();
            let path = scratch.0.join("played.lua");
            let mut catalog = catalog(id);
            let mut host = Host::new([0.; 3]);
            host.direct_end.bind(&catalog, 2, Some(&path), option);
            command(
                &mut host,
                if completed {
                    "Game.End(1,1)"
                } else {
                    "Game.End(0,1)"
                },
            );
            host.finish_direct_end(&mut catalog, Some(stats())).unwrap();
            let tutorial = crate::scenarios::live_tutorial(id as u32);
            assert_eq!(
                catalog.levels[0].attempts(),
                u32::from(completed && !tutorial)
            );
            assert_eq!(catalog.levels[0].completed(), [false, false, completed]);
            if completed && !tutorial {
                assert_eq!(host.result_review(&catalog), Some(ResultReview::Statistics));
                let mut pause = openmt2001::pause::State::default();
                host.close_statistics(&mut pause, &mut []).unwrap();
            }
            let target = if completed && !tutorial {
                if matches!(id, 200001 | 400001) {
                    ResultMenu::Scenarios
                } else {
                    ResultMenu::Main
                }
            } else {
                target
            };
            assert_eq!(
                host.result_review(&catalog),
                Some(ResultReview::Menu(target))
            );
            let mut reopened = catalog.clone();
            openmt2001::campaign_store::load_progress(&mut reopened, &path).unwrap();
            assert_eq!(reopened.levels[0].attempts(), catalog.levels[0].attempts());
            assert_eq!(
                reopened.levels[0].completed(),
                catalog.levels[0].completed()
            );
        }
    }
}

#[test]
fn direct_end_awards_once_to_launch_registration_difficulty_and_profile() {
    let scratch = Scratch::new();
    let profile = scratch.0.join("played.lua");
    let other = scratch.0.join("other.lua");
    let mut catalog = catalog(200001);
    let mut host = Host::new([0.; 3]);
    host.direct_end.bind(&catalog, 2, Some(&profile), 0);
    catalog.selected = Some(2);
    catalog.difficulty = 0;
    host.direct_end.bind(&catalog, 0, Some(&other), 3);
    command(&mut host, "Game.End(1,1); Game.End(1,2)");
    host.finish_direct_end(&mut catalog, Some(stats())).unwrap();
    command(&mut host, "Game.End(1,1)");
    host.finish_direct_end(&mut catalog, Some(stats())).unwrap();
    assert_eq!(catalog.levels[0].attempts(), 1);
    assert_eq!(catalog.levels[0].completed(), [false, false, true]);
    assert!(catalog.levels[1].unlocked());
    assert_eq!(catalog.levels[2].attempts(), 0);
    assert_eq!(catalog.levels[2].completed(), [false; 3]);
    assert_eq!((catalog.selected, catalog.difficulty), (Some(2), 0));
    assert!(profile.exists());
    assert!(!other.exists());
}

#[test]
fn direct_end_non_winning_secondary_counts_attempt_without_awarding_win() {
    for secondary in [-1, 0, 2, 3] {
        let mut catalog = catalog(200001);
        let mut host = Host::new([0.; 3]);
        host.direct_end.bind(&catalog, 2, None, 0);
        command(&mut host, &format!("Game.End(1,{secondary})"));
        host.finish_direct_end(&mut catalog, Some(stats())).unwrap();
        assert_eq!(catalog.levels[0].attempts(), 1);
        assert_eq!(catalog.levels[0].completed(), [false; 3]);
        assert!(!catalog.levels[1].unlocked());
    }
    // Tutorials ignore the secondary argument (4ba2bb).
    let mut catalog = catalog(100001);
    let mut host = Host::new([0.; 3]);
    host.direct_end.bind(&catalog, 2, None, 0);
    command(&mut host, "Game.End(1,2)");
    host.finish_direct_end(&mut catalog, None).unwrap();
    assert_eq!(catalog.levels[0].completed(), [false, false, true]);
    assert_eq!(catalog.levels[0].attempts(), 0);
}

#[test]
fn direct_end_failed_persistence_retains_award_and_original_request() {
    let scratch = Scratch::new();
    let parent = scratch.0.join("blocked");
    std::fs::write(&parent, b"file").unwrap();
    let mut catalog = catalog(200001);
    let mut host = Host::new([0.; 3]);
    host.direct_end
        .bind(&catalog, 2, Some(&parent.join("profile.lua")), 0);
    command(&mut host, "Game.End(1,1)");
    assert!(host.finish_direct_end(&mut catalog, Some(stats())).is_err());
    assert!(host.direct_end.applied);
    assert!(!host.result_completed);
    assert_eq!(catalog.levels[0].attempts(), 1);
    command(&mut host, "Game.End(0,0)");
    assert!(host.finish_direct_end(&mut catalog, Some(stats())).is_err());
    assert_eq!(catalog.levels[0].attempts(), 1);
    std::fs::remove_file(&parent).unwrap();
    std::fs::create_dir(&parent).unwrap();
    host.finish_direct_end(&mut catalog, Some(stats())).unwrap();
    assert_eq!(catalog.levels[0].attempts(), 1);
    assert!(host.result_completed);
}

#[test]
fn ordered_host_finish_samples_active_history_once_even_after_persistence_retry() {
    use Step::*;
    let mut host = Host::new([0.; 3]);
    let mut catalog = catalog(200001);
    host.direct_end.bind(&catalog, 2, None, 0);
    host.game_active = true;
    command(&mut host, "Game.End(1,1)");
    let mut history = openmt2001::player_history::State::default();
    let mut account = [0; 440];
    account[0xc] = 1;
    account[0x1a8..0x1ac].copy_from_slice(&1i32.to_le_bytes());
    let mut order = Vec::new();
    let mut fail_write = true;
    let mut effects = |host: &mut Host, step| {
        order.push(step);
        match step {
            History => {
                assert!(host.game_active);
                history.sample(&[account], |metric, _| {
                    use openmt2001::player_history::{Metric, Value};
                    Ok(match metric {
                        Metric::BusinessCount => Value::Integer(2),
                        _ => Value::Float(3.),
                    })
                })?;
            }
            Inactive => {
                host.game_active = false;
                host.running = false;
            }
            Destination => host.apply_direct_end(&mut catalog, Some(stats()))?,
            Persist if fail_write => {
                fail_write = false;
                return Err("profile write refused".into());
            }
            Persist => host.persist_direct_end(&catalog)?,
            ClearOption => host.complete_direct_end(),
            _ => {}
        }
        Ok(true)
    };
    assert!(host.run_end_steps(&mut effects).is_err());
    assert!(!host.result_completed);
    host.run_end_steps(&mut effects).unwrap();
    host.run_end_steps(&mut effects).unwrap();
    assert_eq!(
        order,
        [
            History,
            StopFireworks,
            HideScenes,
            ResetTransport,
            InputPause,
            Mode0,
            Mode4,
            Inactive,
            Frontend,
            Destination,
            Residents,
            TimedCommands,
            ScriptEvents,
            Persist,
            Persist,
            ClearOption
        ]
    );
    for series in 0..6 {
        assert_eq!(history.count(0, series), Some(1));
    }
    assert_eq!(catalog.levels[0].attempts(), 1);
    assert!(host.result_completed);
}

#[test]
fn direct_end_retires_nested_scheduled_and_catch_events_despite_later_lua_error() {
    for later_error in [false, true] {
        let mut vm = openmt2001::lua4::Runtime::new().unwrap();
        vm.register_coerced("End", 707, "E").unwrap();
        vm.register_event_triggers(7).unwrap();
        vm.register_prompt_dismiss("Dismiss", 725, 749).unwrap();
        vm.retire_on_end(true);
        let source = format!(
            r"
            calls=0
            function EVENT_Late(a) calls=calls+1; return 0 end
            function EVENTINITIALISE_Late(a) calls=calls+1 end
            function CATCHEVENT_InterfacePromptDismiss(a) calls=calls+1 end
            function CATCHEVENT_Late(a) calls=calls+1 end
            function EVENT_Ender(a)
                End(1,1)
                after=1
                C_TriggerEvent('Late',0,0)
                Dismiss()
                {}
                return 1
            end
        ",
            if later_error {
                "missing_after_end()"
            } else {
                ""
            }
        );
        vm.execute("end test", source.as_bytes(), &mut |_, _| Ok(None))
            .unwrap();
        let mut events = openmt2001::script_events::Events::default();
        for name in ["EVENT_Ender", "EVENT_Late"] {
            events.append(openmt2001::script_events::Event {
                reference: vm.reference_function(name).unwrap().unwrap(),
                remaining: 1,
                argument: 0,
            });
        }
        let mut host = Host::new([0.; 3]);
        let mut catalog = catalog(200001);
        host.direct_end.bind(&catalog, 2, None, 0);
        let mut hooks = openmt2001::session::Hooks::new();
        let mut callback = |id, args: &[Value], _: &mut openmt2001::script_events::Events| {
            assert_eq!(id, 707, "no event admission or dismissal after End");
            hooks.command(level_script::Command::ResultEnd, args)?;
            host.observe_direct_end(args);
            Ok(None)
        };
        let mut controls = Host::new([0.; 3]).policy.scheduler;
        controls.iterations = 4;
        controls.alternate_script_active = true;
        let mut clock = openmt2001::clock::Clock {
            calendar: [0; 5],
            timing: [0, 0, 0, 0, 0, 2],
        };
        let result = openmt2001::scheduler::advance(&mut clock, &mut controls, |event, _, _| {
            if vm.session_ended() {
                return Err("ended batch".into());
            }
            if matches!(event, openmt2001::scheduler::Event::Helper(0x4d5b40)) {
                vm.tick_events(&mut events, &mut callback)?;
                if vm.session_ended() {
                    return Err("ended batch".into());
                }
            }
            Ok(0)
        });
        assert!(result.is_err());
        assert_eq!(
            clock.timing[0], 1,
            "End stops the remaining three logic ticks"
        );
        assert!(vm.session_ended());
        assert_eq!(vm.warnings().count, 0, "retirement is not a Lua warning");
        assert_eq!(vm.number("after").unwrap(), None);
        assert_eq!(vm.number("calls").unwrap(), Some(0.));
        vm.tick_events(&mut events, &mut callback).unwrap();
        vm.call("CATCHEVENT_Late", &[0.], &mut |_, _| {
            panic!("retired catch ran")
        })
        .unwrap();
        assert!(
            !vm.dispatch_catch("CATCHEVENT_Late", 0, &mut |_, _| panic!(
                "retired catch ran"
            ))
            .unwrap()
        );
        assert!(
            vm.trigger_named("Late", 0, &mut |_, _| panic!("retired event ran"))
                .unwrap()
                .is_none()
        );
        assert_eq!(vm.number("calls").unwrap(), Some(0.));
        host.finish_direct_end(&mut catalog, Some(stats())).unwrap();
        assert!(host.result_completed && host.failure.is_none());
        assert_eq!(catalog.levels[0].attempts(), 1);
        assert_eq!(hooks.commands.len(), 1);
    }
}

#[test]
fn direct_end_unwinds_the_entered_rust_continuation_after_lua_returns() {
    let mut vm = openmt2001::lua4::Runtime::new().unwrap();
    vm.register_coerced("End", 707, "E").unwrap();
    vm.retire_on_end(true);
    let mut host = Host::new([0.; 3]);
    let mut catalog = catalog(200001);
    host.direct_end.bind(&catalog, 2, None, 0);
    let mut rust_continued = false;
    let invocation = vm.execute("finish", b"End(1,1); after=1", &mut |id, args| {
        assert_eq!(id, 707);
        host.observe_direct_end(args);
        Ok(None)
    });
    let invocation = invocation.map(|()| {
        rust_continued = true;
    });
    assert!(invocation.is_err());
    assert!(!rust_continued);
    assert_eq!(vm.number("after").unwrap(), None);
    host.finish_direct_end(&mut catalog, Some(stats())).unwrap();
    assert!(host.result_completed);
    assert_eq!(catalog.levels[0].attempts(), 1);
}

#[test]
fn public_effect_receipts_precede_cleanup_profile_and_completion() {
    use Step::*;
    use camera_bridge::EndPresentation as Ui;
    for fail_frontend in [false, true] {
        let scratch = Scratch::new();
        let profile = scratch.0.join("profile.lua");
        let mut catalog = catalog(200001);
        let mut host = Host::new([0.; 3]);
        host.direct_end.bind(&catalog, 2, Some(&profile), 0);
        host.enable_direct_end_presentation();
        command(&mut host, "Game.End(1,1)");
        let applied = std::cell::RefCell::new(Vec::new());
        let cleaned = std::cell::Cell::new(false);
        let mut transaction = |host: &mut Host, step| {
            let effect = match step {
                StopFireworks => Some(Ui::StopFireworks),
                HideScenes => Some(Ui::HideScenes),
                ResetTransport => Some(Ui::ResetTransport),
                Mode0 => Some(Ui::Mode0),
                Mode4 => Some(Ui::Mode4),
                Frontend => Some(Ui::Frontend),
                _ => None,
            };
            if let Some(effect) = effect {
                // Same production request/receipt consumer as apply_end_step.
                return host.poll_end_presentation(effect);
            }
            match step {
                Destination => host.apply_direct_end(&mut catalog, Some(stats()))?,
                Residents => {
                    assert_eq!(
                        applied.borrow().as_slice(),
                        [
                            Ui::StopFireworks,
                            Ui::HideScenes,
                            Ui::ResetTransport,
                            Ui::Mode0,
                            Ui::Mode4,
                            Ui::Frontend
                        ]
                    );
                    cleaned.set(true);
                }
                Persist => {
                    assert!(cleaned.get());
                    host.persist_direct_end(&catalog)?;
                }
                ClearOption => {
                    assert!(profile.exists());
                    host.complete_direct_end();
                }
                _ => {}
            }
            Ok(true)
        };
        for expected in [
            Ui::StopFireworks,
            Ui::HideScenes,
            Ui::ResetTransport,
            Ui::Mode0,
            Ui::Mode4,
            Ui::Frontend,
        ] {
            host.run_end_steps(&mut transaction).unwrap();
            let mut requests = host.direct_end.take_presentation();
            assert_eq!(requests.len(), 1);
            let request = requests.pop().unwrap();
            assert_eq!(request.step(), &expected);
            // Merely sending or receiving the Status is not completion.
            host.run_end_steps(&mut transaction).unwrap();
            assert!(host.direct_end.take_presentation().is_empty());
            assert!(!host.result_completed && !cleaned.get() && !profile.exists());
            let result = request.apply(|effect, first| {
                assert!(first);
                assert!(!host.result_completed && !cleaned.get() && !profile.exists());
                if fail_frontend && effect == Ui::Frontend {
                    return Err("frontend failed".into());
                }
                applied.borrow_mut().push(effect);
                Ok(true)
            });
            // A copied publication cannot replay either success or failure.
            assert_eq!(
                request.clone().apply(|_, _| panic!("effect replayed")),
                result
            );
            if fail_frontend && expected == Ui::Frontend {
                assert_eq!(result, Err("frontend failed".into()));
                assert_eq!(
                    host.run_end_steps(&mut transaction),
                    Err("Direct End Frontend: frontend failed".into())
                );
                assert!(!host.result_completed && !cleaned.get() && !profile.exists());
                break;
            }
            result.unwrap();
        }
        if !fail_frontend {
            host.run_end_steps(&mut transaction).unwrap();
            assert!(host.result_completed && cleaned.get() && profile.exists());
            assert!(
                !host.direct_end_pending(),
                "completed statistics must accept Close"
            );
        }
        assert_eq!(catalog.levels[0].attempts(), u32::from(!fail_frontend));
    }
}

#[test]
fn terminal_end_unwinds_nested_initializers_and_script_loader_without_resuming_lua() {
    for source in [
        "End(1,1); after=1",
        "C_TriggerEvent('Finish',0,0); after=1",
        "C_TriggerEvent('Body',0,0); after=1",
        "C_RunScript('finish.lua'); after=1",
    ] {
        let mut vm = openmt2001::lua4::Runtime::new().unwrap();
        vm.register_coerced("End", 707, "E").unwrap();
        vm.register_event_triggers(7).unwrap();
        vm.register_script_loader("C_RunScript").unwrap();
        vm.script_buffer("finish.lua", b"End(1,1); inner_after=1")
            .unwrap();
        vm.execute("functions", b"function EVENTINITIALISE_Finish(a) End(1,1); inner_after=1 end; function EVENT_Finish(a) inner_after=1 end; function EVENT_Body(a) End(1,1); inner_after=1; return 1 end", &mut |_, _| Ok(None)).unwrap();
        vm.retire_on_end(true);
        let mut calls = 0;
        assert!(
            vm.execute("end", source.as_bytes(), &mut |id, _| {
                assert_eq!(id, 707);
                calls += 1;
                Ok(None)
            })
            .is_err()
        );
        assert_eq!(calls, 1);
        assert!(vm.session_ended());
        assert_eq!(vm.warnings().count, 0, "retirement is not a Lua warning");
        assert_eq!(vm.number("after").unwrap(), None);
        assert_eq!(vm.number("inner_after").unwrap(), None);
    }
    // Connected and dedicated result VMs keep End's ordinary return behavior.
    let mut vm = openmt2001::lua4::Runtime::new().unwrap();
    vm.register_coerced("End", 707, "E").unwrap();
    vm.retire_on_end(false);
    vm.execute("sequence", b"End(1,1); after=1", &mut |_, _| Ok(None))
        .unwrap();
    assert!(!vm.session_ended());
    assert_eq!(vm.number("after").unwrap(), Some(1.));
}

#[test]
fn asynchronous_effect_receipt_yields_without_publishing_success() {
    let effect = camera_bridge::EndEffect::new(camera_bridge::EndPresentation::Frontend);
    assert!(
        !effect
            .apply(|_, first| {
                assert!(first);
                Ok(false)
            })
            .unwrap()
    );
    assert!(!effect.completed().unwrap());
    assert!(
        !effect
            .apply(|_, first| {
                assert!(!first);
                Ok(false)
            })
            .unwrap()
    );
    assert!(!effect.completed().unwrap());
    assert!(
        effect
            .apply(|_, first| {
                assert!(!first);
                Ok(true)
            })
            .unwrap()
    );
    assert!(effect.completed().unwrap());
}

#[test]
fn pending_direct_end_cannot_resume_or_save_through_a_stale_options_hold() {
    let mut host = Host::new([0.; 3]);
    let mut pause = openmt2001::pause::State::default();
    let mut timers = openmt2001::timers::startup_tasks([0; 20]);
    host.set_running(true);
    host.options(&mut pause, &mut timers, true).unwrap();
    assert!(host.options_save_allowed(&pause, &timers));
    command(&mut host, "Game.End(1,1)");
    assert!(!host.options_save_allowed(&pause, &timers));
    host.options(&mut pause, &mut timers, false).unwrap();
    host.set_running(true);
    assert!(!host.running);
    assert!(!host.result_completed);
}

#[test]
fn lost_public_end_delivery_fails_without_awarding_or_replaying() {
    use camera_bridge::EndPresentation as Ui;
    for step in [
        Ui::StopFireworks,
        Ui::HideScenes,
        Ui::ResetTransport,
        Ui::Mode0,
        Ui::Mode4,
        Ui::Frontend,
    ] {
        let mut host = Host::new([0.; 3]);
        let catalog = catalog(200001);
        host.direct_end.bind(&catalog, 2, None, 0);
        host.enable_direct_end_presentation();
        command(&mut host, "Game.End(1,1)");
        assert!(!host.poll_end_presentation(step.clone()).unwrap());
        let effects = host.direct_end.take_presentation();
        let last_ui_copy = effects[0].clone();
        drop(effects); // A copied Status must not prematurely cancel End.
        assert!(!host.poll_end_presentation(step.clone()).unwrap());
        drop(last_ui_copy); // UI torn down or a Status reply receiver was dropped.
        let error = host.poll_end_presentation(step).unwrap_err();
        assert!(host.direct_end_presentation_failed());
        assert!(error.contains("UI delivery dropped before acknowledgement"));
        host.fail(error);
        assert!(!host.running && host.failure.is_some());
        assert!(!host.result_completed && !host.direct_end.applied);
        assert_eq!(catalog.levels[0].attempts(), 0);
        assert!(host.direct_end.take_presentation().is_empty());
    }
}

#[test]
fn slow_or_unserviced_end_keeps_its_owner_and_completed_receipts_survive_drop() {
    use camera_bridge::EndPresentation as Ui;
    let mut host = Host::new([0.; 3]);
    let mut pause = openmt2001::pause::State::default();
    let mut timers = openmt2001::timers::startup_tasks([0; 20]);
    host.enable_direct_end_presentation();
    command(&mut host, "Game.End(1,1)");
    host.focus(&mut pause, &mut timers, false, |_| {
        Ok(openmt2001::native_input::focus::Prefix::Complete(None))
    })
    .unwrap();
    assert!(host.direct_end_pending());
    assert!(!host.poll_end_presentation(Ui::Frontend).unwrap());
    // Worker polls (including while unfocused/minimised) are not UI service.
    for _ in 0..10_000 {
        assert!(!host.poll_end_presentation(Ui::Frontend).unwrap());
        assert!(host.direct_end_pending() && host.failure.is_none());
    }
    host.focus(&mut pause, &mut timers, true, |_| {
        Ok(openmt2001::native_input::focus::Prefix::Complete(None))
    })
    .unwrap();
    let effects = host.direct_end.take_presentation();
    for _ in 0..1_000 {
        // Even serviced UI passes cannot prove that an async decoder is lost.
        assert!(!effects[0].apply(|_, _| Ok(false)).unwrap());
        assert!(!host.poll_end_presentation(Ui::Frontend).unwrap());
    }
    assert!(
        effects[0]
            .apply(|_, first| {
                assert!(!first);
                Ok(true)
            })
            .unwrap()
    );
    drop(effects);
    assert!(host.poll_end_presentation(Ui::Frontend).unwrap());
    assert!(host.failure.is_none());
    assert!(!host.direct_end_presentation_failed());
}

#[test]
fn retiring_end_owner_cancels_even_an_unpublished_status() {
    use camera_bridge::EndPresentation as Ui;
    for published in [false, true] {
        let mut host = Host::new([0.; 3]);
        host.enable_direct_end_presentation();
        command(&mut host, "Game.End(1,1)");
        assert!(!host.poll_end_presentation(Ui::StopFireworks).unwrap());
        let delivery = published.then(|| host.direct_end.take_presentation());
        host.retire_direct_end_presentation();
        assert!(host.direct_end_presentation_failed());
        assert!(
            host.failure
                .as_ref()
                .unwrap()
                .contains("retired before completion")
        );
        assert!(!host.result_completed && !host.direct_end.applied);
        drop(delivery);
    }
    // A clean completed End, and ordinary non-End retirement, stay clean.
    let mut host = Host::new([0.; 3]);
    host.enable_direct_end_presentation();
    host.retire_direct_end_presentation();
    assert!(host.failure.is_none());
    command(&mut host, "Game.End(1,1)");
    host.result_completed = true;
    host.retire_direct_end_presentation();
    assert!(host.failure.is_none());
}

#[test]
fn dropping_failed_delivery_preserves_the_presenter_error() {
    use camera_bridge::EndPresentation as Ui;
    let mut host = Host::new([0.; 3]);
    host.enable_direct_end_presentation();
    assert!(!host.poll_end_presentation(Ui::HideScenes).unwrap());
    let effects = host.direct_end.take_presentation();
    assert!(
        effects[0]
            .apply(|_, _| Err("presenter error".into()))
            .is_err()
    );
    drop(effects);
    assert_eq!(
        host.poll_end_presentation(Ui::HideScenes),
        Err("Direct End HideScenes: presenter error".into())
    );
}
