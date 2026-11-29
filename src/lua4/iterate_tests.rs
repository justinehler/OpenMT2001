use super::*;

fn runtime() -> Runtime {
    let mut vm = Runtime::new().unwrap();
    vm.register_iterate().unwrap();
    vm
}

#[test]
fn iterate_filters_entries_and_preserves_key_value_identity() {
    let mut vm = runtime();
    vm.execute(
        "filter",
        br"
        first={id=10}; second={id=20}
        entries={alpha=first,beta=second,number=3,text='skip'}
        entries.fn=function() end
        seen=0; correct=1
        function visit(key,value)
            if entries[key]~=value then correct=0 end
            if key=='alpha' then seen=seen+1 end
            if key=='beta' then seen=seen+2 end
        end
        result=C_Iterate(entries,visit)
        exhausted=(result==nil)
        empty=(C_Iterate({},nil)==nil)
        scalar=(C_Iterate({1,'x'},nil)==nil)
    ",
        &mut |_, _| unreachable!(),
    )
    .unwrap();
    for (key, value) in [
        ("seen", 3.),
        ("correct", 1.),
        ("exhausted", 1.),
        ("empty", 1.),
        ("scalar", 1.),
    ] {
        assert_eq!(vm.number(key).unwrap(), Some(value), "{key}");
    }
}

#[test]
fn iterate_uses_lua4_hash_node_order_and_stops_at_first_non_nil() {
    let mut vm = runtime();
    vm.execute(
        "order",
        br"
        entries={}; entries[1]={}; entries[4]={}; entries[2]={}
        order=0
        function visit(key,value) order=order*10+key end
        C_Iterate(entries,visit)
        calls=0; token={}
        function stop(key,value) calls=calls+1; return token,123 end
        same=(C_Iterate(entries,stop)==token)
        function zero(key,value) return 0 end
        zero_result=C_Iterate(entries,zero)
        function text(key,value) return 'found' end
        text_result=(C_Iterate(entries,text)=='found')
        function closure(key,value) return visit end
        function_result=(C_Iterate(entries,closure)==visit)
    ",
        &mut |_, _| unreachable!(),
    )
    .unwrap();
    for (key, value) in [
        ("order", 412.),
        ("calls", 1.),
        ("same", 1.),
        ("zero_result", 0.),
        ("text_result", 1.),
        ("function_result", 1.),
    ] {
        assert_eq!(vm.number(key).unwrap(), Some(value), "{key}");
    }
}

#[test]
fn iterate_nested_calls_keep_independent_traversal_and_results() {
    let mut vm = runtime();
    vm.execute(
        "nested",
        br"
        count=0
        function inner(key,value) count=count+value.id end
        function outer(key,value) C_Iterate(value,inner) end
        C_Iterate({{a={id=2},skip=7},{b={id=3}}},outer)
        function find(key,value) return value.id end
        function nested_result(key,value) return C_Iterate(value,find) end
        result=C_Iterate({{a={id=19}}},nested_result)
    ",
        &mut |_, _| unreachable!(),
    )
    .unwrap();
    assert_eq!(vm.number("count").unwrap(), Some(5.));
    assert_eq!(vm.number("result").unwrap(), Some(19.));
}

#[test]
fn iterate_callback_errors_escape_protected_c_boundary_and_vm_recovers() {
    let mut vm = runtime();
    vm.register("fail", 900).unwrap();
    let error = vm
        .execute(
            "callback error",
            br"
        after=0
        function inner(key,value) fail() end
        function outer(key,value) C_Iterate(value,inner) end
        C_Iterate({{a={}}},outer)
        after=1
    ",
            &mut |id, _| {
                assert_eq!(id, 900);
                Err("iteration callback failed".into())
            },
        )
        .unwrap_err();
    assert!(error.contains("iteration callback failed"), "{error}");
    assert_eq!(vm.number("after").unwrap(), Some(0.));
    assert!(
        vm.execute(
            "Lua error",
            b"C_Iterate({{}},function(k,v) missing_function() end)",
            &mut |_, _| unreachable!()
        )
        .is_err()
    );
    vm.execute(
        "recover",
        b"answer=C_Iterate({{}},function(k,v) return 7 end)",
        &mut |_, _| unreachable!(),
    )
    .unwrap();
    assert_eq!(vm.number("answer").unwrap(), Some(7.));
}
