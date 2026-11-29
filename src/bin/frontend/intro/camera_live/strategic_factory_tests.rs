use super::*;

const ROOT: u32 = 0x58e8d0;
const CHILD: u32 = 0x10000000;
const VTABLE: u32 = 0x20000000;

fn cells() -> Cells {
    // Synthetic PE header with no sections; every consumed owner/table cell
    // below is explicitly initialized. No executable payload is embedded.
    let mut pe = vec![0; 0xd8];
    pe[..2].copy_from_slice(b"MZ");
    pe[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    pe[0x80..0x84].copy_from_slice(b"PE\0\0");
    for (at, value) in [(0x84, 0x14cu16), (0x94, 64), (0x98, 0x10b)] {
        pe[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }
    pe[0xb4..0xb8].copy_from_slice(&0x400000u32.to_le_bytes());
    let mut c = Cells::process_allocation(&pe).unwrap();
    c.heap_allocation(ROOT, 0x2c).unwrap();
    c.set_word(ROOT + 0x28, CHILD).unwrap();
    c
}

fn child(c: &mut Cells, index: u32, dispatch: u32, handler: u32, shown: u8, next: u32) {
    let p = CHILD + index * 0x400;
    let vtable = VTABLE + index * 0x20;
    c.heap_allocation(p, 0x400).unwrap();
    c.heap_allocation(vtable, 0x1c).unwrap();
    c.set_word(p, vtable).unwrap();
    c.set_word(vtable + 0x14, dispatch).unwrap();
    c.set_word(vtable + 0x18, handler).unwrap();
    c.set_byte(p + 0x1c, shown).unwrap();
    c.set_word(p + 0x28, 0).unwrap();
    c.set_word(p + 0x2c, next).unwrap();
}

#[test]
fn known_classes_use_specialized_slot_and_retain_phase11_state() {
    let mut c = cells();
    let handlers = [
        0x43fb70, 0x430690, 0x431c90, 0x42c9e0, 0x443360, 0x42f2b0, 0x42efe0,
    ];
    for (i, &handler) in handlers.iter().enumerate() {
        let index = i as u32;
        let p = CHILD + index * 0x400;
        let next = if i + 1 == handlers.len() {
            0
        } else {
            p + 0x400
        };
        child(&mut c, index, 0x43e870, handler, 1, next);
        let state = match handler {
            0x42c9e0 | 0x42f2b0 => Some(0x148),
            0x443360 => Some(0x331),
            0x42efe0 => Some(0x13c),
            _ => None,
        };
        if let Some(offset) = state {
            c.set_byte(p + offset, 0xa5).unwrap();
            if handler != 0x42efe0 {
                c.set_byte(p + offset + 1, 0x5a).unwrap();
            }
        }
    }
    let mut tree = tree(&c).unwrap();
    assert_eq!(tree.nodes.len(), handlers.len());
    for after_dispatch in [false, true] {
        if after_dispatch {
            tree.dispatch11().unwrap();
        }
        let current = if after_dispatch { 0 } else { 0xa5 };
        let previous = if after_dispatch { 0xa5 } else { 0x5a };
        for (i, &call) in handlers.iter().enumerate() {
            let handler = &tree.nodes[&(CHILD + i as u32 * 0x400)].handler;
            match (call, handler) {
                (0x43fb70, Handler::Ret43fb70)
                | (0x430690, Handler::Report430690)
                | (0x431c90, Handler::Selector431c90) => {}
                (
                    0x42c9e0,
                    Handler::Button {
                        pulse,
                        previous: old,
                    },
                )
                | (
                    0x443360,
                    Handler::Action {
                        pulse,
                        previous: old,
                    },
                ) => {
                    assert_eq!((*pulse, *old), (current, previous));
                }
                (
                    0x42f2b0,
                    Handler::Image {
                        changed,
                        previous: old,
                    },
                ) => {
                    assert_eq!((*changed, *old), (current, previous));
                }
                (0x42efe0, Handler::Slider { changed }) => assert_eq!(*changed, current),
                _ => panic!("specialized target {call:08x} resolved to {handler:?}"),
            }
        }
    }
}

#[test]
fn unknown_specialized_handler_is_an_explicit_reached_error() {
    let mut c = cells();
    child(&mut c, 0, 0x43e870, 0x12345678, 0, 0);
    let mut tree = tree(&c).unwrap();
    assert!(matches!(
        tree.nodes[&CHILD].handler,
        Handler::Unported(0x12345678)
    ));
    tree.dispatch11().unwrap(); // Hidden unknown children remain unreached.
    tree.nodes.get_mut(&CHILD).unwrap().shown = 1;
    assert_eq!(
        tree.dispatch11().unwrap_err(),
        "C reached unported phase11 child handler 12345678"
    );
}

#[test]
fn unsupported_dispatcher_rejects_even_hidden_known_specializations() {
    for dispatch in [0, 0x42c9e0, 0x12345678] {
        let mut c = cells();
        // No pulse fields: rejection must precede specialized state decoding.
        child(&mut c, 0, dispatch, 0x42c9e0, 0, 0);
        assert_eq!(
            tree(&c).unwrap_err(),
            format!(
                "C child 10000000 vtable 20000000 has unsupported dispatcher {dispatch:08x} at +14"
            )
        );
    }
}
