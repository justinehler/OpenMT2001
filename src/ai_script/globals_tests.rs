use super::*;

fn load(source: &[u8], hour: i32) -> AiScript {
    let mut script = AiScript::new().unwrap();
    script
        .load(&mut [], &mut vec![], source, None, hour)
        .unwrap();
    script
}
fn call(script: &mut AiScript, name: &str, arguments: &[f64], hour: i32) {
    script
        .call(&mut [], &mut vec![], name, arguments, hour)
        .unwrap();
}
fn number(script: &mut AiScript, name: &str) -> f64 {
    script.runtime.number(name).unwrap().unwrap()
}

#[test]
fn add_bus_demand_appends_signed_pairs_and_preserves_record_tails() {
    let mut script = load(
        br#"
        function capture(...) count=arg.n end
        function append(a,b) capture(C_AddBusDemand(a,b,999)) end
        function defaults() capture(C_AddBusDemand('invalid',nil)) end
    "#,
        0,
    );
    script.globals.demand_memo.fill([0xa5; 16]);
    for (category, amount, expected) in [
        (8.9, -12.9, [8i32, -12i32]),
        (8., 4294967297.9, [8, 1]),
        (-3.5, 2147483648., [-3, i32::MIN]),
    ] {
        let index = script.globals.demand_count as usize;
        call(&mut script, "append", &[category, amount], 0);
        assert_eq!(number(&mut script, "count"), 0.);
        let mut row = [0xa5; 16];
        row[..4].copy_from_slice(&expected[0].to_le_bytes());
        row[4..8].copy_from_slice(&expected[1].to_le_bytes());
        assert_eq!(script.globals.demand_memo[index], row);
        assert_eq!(script.globals.demand_count as usize, index + 1);
        assert_eq!(script.globals.demand_memo[index + 1], [0xa5; 16]);
    }
    call(&mut script, "defaults", &[], 0);
    assert_eq!(script.globals.demand_memo[3][..8], [0; 8]);
    assert_eq!(script.globals.max_block_potential, 0);
    assert_eq!(script.globals.block_profit_threshold, 0);
}

#[test]
fn block_threshold_writes_live_signed_word_with_lua_coercion() {
    let mut script = load(
        br#"
        function capture(...) count=arg.n end
        function set(a) capture(C_SetBlockProfitThreshold(a)) end
        function strings() capture(C_SetBlockProfitThreshold('-19.8')) end
        function missing() capture(C_SetBlockProfitThreshold()) end
    "#,
        0,
    );
    script.globals.max_block_potential = 99;
    call(&mut script, "strings", &[], 0);
    assert_eq!(script.globals.block_profit_threshold, -19);
    call(&mut script, "set", &[4294967297.9], 0);
    assert_eq!(script.globals.block_profit_threshold, 1);
    call(&mut script, "missing", &[], 0);
    assert_eq!(script.globals.block_profit_threshold, 0);
    assert_eq!(script.globals.max_block_potential, 99);
    assert_eq!(number(&mut script, "count"), 0.);
    assert_eq!(script.globals.demand_count, 0);
}

#[test]
fn maximum_potential_writes_live_signed_word_with_lua_coercion() {
    let mut script = load(
        br#"
        function capture(...) count=arg.n end
        function set(a) capture(C_SetMaxBlockPotential(a)) end
        function strings() capture(C_SetMaxBlockPotential('27.9')) end
        function invalid() capture(C_SetMaxBlockPotential({})) end
    "#,
        0,
    );
    script.globals.block_profit_threshold = -33;
    call(&mut script, "strings", &[], 0);
    assert_eq!(script.globals.max_block_potential, 27);
    call(&mut script, "set", &[2147483648.], 0);
    assert_eq!(script.globals.max_block_potential, i32::MIN);
    call(&mut script, "invalid", &[], 0);
    assert_eq!(script.globals.max_block_potential, 0);
    assert_eq!(script.globals.block_profit_threshold, -33);
    assert_eq!(number(&mut script, "count"), 0.);
}

#[test]
fn game_hours_uses_live_hour_signed_comparison_and_wrapping_subtraction() {
    let mut script = load(
        br#"
        function capture(...) count=arg.n; result=arg[1] end
        function get(a) capture(C_GetGameHours(a,99)) end
        function strings() capture(C_GetGameHours('8.9')) end
        function missing() capture(C_GetGameHours()) end
    "#,
        0,
    );
    for (hour, target, expected) in [
        (10, 13.9, 3),
        (10, 8.9, 22),
        (10, 10., 24),
        (10, -30., -16),
        (10, 50., 40),
        (i32::MIN, 2147483647., -1),
        (i32::MAX, -2147483648., 25),
        (10, 4294967304., 22),
    ] {
        call(&mut script, "get", &[target], hour);
        assert_eq!(number(&mut script, "result"), f64::from(expected));
        assert_eq!(number(&mut script, "count"), 1.);
    }
    call(&mut script, "strings", &[], 10);
    assert_eq!(number(&mut script, "result"), 22.);
    call(&mut script, "missing", &[], 10);
    assert_eq!(number(&mut script, "result"), 14.);
    assert_eq!(script.globals, Globals::default());
}

#[test]
fn debug_print_accepts_arbitrary_values_and_returns_nothing() {
    let mut script = load(
        br#"
        function capture(...) count=arg.n end
        capture(C_DebugPrint({}, function() end, nil, 'hello', 3))
        function empty() capture(C_DebugPrint()) end
    "#,
        0,
    );
    assert_eq!(number(&mut script, "count"), 0.);
    call(&mut script, "empty", &[], 0);
    assert_eq!(number(&mut script, "count"), 0.);
    assert_eq!(script.globals, Globals::default());
}

#[test]
fn trigger_event_uses_shared_live_queue_initializers_and_ai_reference_owner() {
    let mut script = load(
        br#"
        trace=0; child=0; parent=0
        function capture(...) count=arg.n end
        function EVENTINITIALISE_Parent(a) trace=trace*10+1; initial=a end
        function EVENT_Parent(a)
            parent=parent+1; trace=trace*10+2; received=a
            C_TriggerEvent('Child','1.9','-3.9')
        end
        function EVENTINITIALISE_Child(a) trace=trace*10+3; child_initial=a end
        function EVENT_Child(a)
            trace=trace*10+4; child=child+1; child_argument=a
            C_SetMaxBlockPotential('123.9'); remaining_hours=C_GetGameHours(12)
        end
        function EVENT_Tail(a) trace=trace*10+5 end
        function start()
            capture(C_TriggerEvent('Parent','1.9','7.9'))
            C_TriggerEvent('Tail',2,0)
        end
    "#,
        0,
    );
    call(&mut script, "start", &[], 0);
    assert_eq!(number(&mut script, "count"), 0.);
    assert_eq!(number(&mut script, "trace"), 1.);
    assert_eq!(number(&mut script, "initial"), 7.);
    let mut events = crate::script_events::Events::default();
    let mut level = Runtime::new().unwrap();
    // A level-owned tail guarantees a nested append is encountered during
    // this same pass (0x4d5b40 captures next before invoking each node).
    level
        .execute(
            "level",
            b"level_called=0; function EVENT_Level(a) level_called=a end",
            &mut |_, _| Ok(None),
        )
        .unwrap();
    let reference = level.reference_function("EVENT_Level").unwrap().unwrap();
    script.admit_pending(&mut events);
    events.append(crate::script_events::Event {
        reference,
        remaining: 2,
        argument: 88,
    });
    assert!(
        events.pending_owned()[..2]
            .iter()
            .all(|(owner, _)| *owner == crate::script_events::Owner::Ai)
    );
    for expected in [1234., 12345.] {
        level
            .tick_events_with_ai(
                &mut events,
                &mut |vm, event, _| {
                    vm.call_reference(event.reference, event.argument, &mut |_, _| Ok(None))
                },
                &mut script.event_host(&mut [], &mut vec![], 10),
            )
            .unwrap();
        assert_eq!(number(&mut script, "trace"), expected);
    }
    assert!(events.pending().is_empty());
    assert_eq!(number(&mut script, "received"), 7.);
    assert_eq!(number(&mut script, "child_initial"), -3.);
    assert_eq!(number(&mut script, "child_argument"), -3.);
    assert_eq!(number(&mut script, "child"), 1.);
    assert_eq!(script.globals.max_block_potential, 123);
    assert_eq!(number(&mut script, "remaining_hours"), 2.);
    assert_eq!(level.number("level_called").unwrap(), Some(88.));
}

#[test]
fn zero_delay_trigger_runs_synchronously_and_retains_returned_countdown() {
    let mut script = load(
        br#"
        calls=0; trace=0
        function EVENTINITIALISE_Now(a) trace=trace*10+1 end
        function EVENT_Now(a) calls=calls+1; argument=a; return '2.9' end
        C_TriggerEvent('Now',nil,'4294967297.9')
        trace=trace*10+2
        C_TriggerEvent('Now',-1,-9)
    "#,
        10,
    );
    assert_eq!(number(&mut script, "calls"), 1.);
    assert_eq!(number(&mut script, "trace"), 121.);
    assert_eq!(number(&mut script, "argument"), 1.);
    let mut events = crate::script_events::Events::default();
    script.admit_pending(&mut events);
    let pending = events.pending();
    assert_eq!(pending.len(), 2);
    assert_eq!((pending[0].remaining, pending[0].argument), (2, 1));
    assert_eq!((pending[1].remaining, pending[1].argument), (u32::MAX, -9));
}

#[test]
fn demand_memo_reset_preserves_padding_and_other_globals() {
    let mut globals = Globals {
        max_block_potential: 5,
        block_profit_threshold: 9,
        demand_memo: [[0xa5; 16]; 45],
        demand_count: 45,
    };
    globals.reset_demand_memo();
    assert_eq!(globals.demand_count, 0);
    assert_eq!(
        (globals.max_block_potential, globals.block_profit_threshold),
        (5, 9)
    );
    for row in globals.demand_memo {
        assert_eq!(&row[..4], &(-1i32).to_le_bytes());
        assert_eq!(&row[4..13], &[0; 9]);
        assert_eq!(&row[13..], &[0xa5; 3]);
    }
}
