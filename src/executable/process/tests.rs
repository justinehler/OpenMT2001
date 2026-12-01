use super::*;
use crate::process_runtime::{self, Byte, Error, PickingWrite, SequenceSession};

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

// Invented code contexts, table layout and payload. The two layouts move each
// field independently, change BSS size, move code and change the preferred base.
fn fixture(moved: bool, duplicate: bool) -> (Vec<u8>, Vec<Anchor>, Vec<ProcessBinding>) {
    fixture_fields(moved, duplicate, ROOTS)
}

pub(super) fn fixture_fields(
    moved: bool,
    duplicate: bool,
    fields: &[(u32, u32)],
) -> (Vec<u8>, Vec<Anchor>, Vec<ProcessBinding>) {
    let base = if moved { 0x1800_0000 } else { 0x3100_0000 };
    let code_rva = if moved { 0x7000 } else { 0x2000 };
    let data_rva = if moved { 0x20000 } else { 0x10000 };
    let copies = if duplicate { 2 } else { 1 };
    let code_len = fields.len() * 512 * copies;
    let reloc_offset = 0x400 + code_len;
    let data_offset = reloc_offset + 0x1000;
    let mut bytes = vec![0; data_offset + 64];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&3u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&0xe0u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, base);
    put(&mut bytes, 0xf4, 6);
    put(&mut bytes, 0x120, 0x100000);
    let section = |bytes: &mut [u8], index: usize, rva, virtual_len, offset, len, flags| {
        let at = 0x178 + index * 40;
        put(bytes, at + 8, virtual_len);
        put(bytes, at + 12, rva);
        put(bytes, at + 16, len);
        put(bytes, at + 20, offset);
        put(bytes, at + 36, flags);
    };
    section(
        &mut bytes,
        0,
        code_rva,
        code_len as u32,
        0x400,
        code_len as u32,
        EXECUTE | 0x4000_0000,
    );
    section(
        &mut bytes,
        1,
        data_rva,
        if moved { 0x30000 } else { 0x20000 },
        data_offset as u32,
        64,
        WRITE | 0x4000_0000,
    );
    section(
        &mut bytes,
        2,
        0x100000,
        0x1000,
        reloc_offset as u32,
        0x1000,
        0x4000_0000,
    );
    let mut anchors = Vec::new();
    let mut bindings = Vec::new();
    let mut references = Vec::new();
    for (index, &(canonical, len)) in fields.iter().enumerate() {
        let slot = if moved {
            fields.len() - index
        } else {
            index + 1
        };
        let native = base + data_rva + slot as u32 * if moved { 2048 } else { 1024 };
        bindings.push(ProcessBinding {
            canonical,
            native: UserVa(native),
            len,
        });
        for copy in 0..copies {
            for site in 0..2 {
                let offset = (copy * fields.len() + index) * 512 + site * 256;
                // Distinct invented contexts made entirely of safe non-branch
                // byte values. The operand itself is declared by PE relocations.
                for i in 0..WINDOW {
                    bytes[0x400 + offset + i] =
                        0x10 + ((i * 7 + index * 11 + site * 19) % 48) as u8;
                }
                let operand = base + code_rva + offset as u32 + PREFIX;
                put(
                    &mut bytes,
                    0x400 + offset + PREFIX as usize,
                    native + copy as u32 * 0x10000,
                );
                references.push(operand);
                if copy == 0 {
                    anchors.push(Anchor {
                        root: index,
                        operand,
                        adjust: 0,
                        digest: [0; 32],
                    });
                }
            }
        }
    }
    let mut pages: BTreeMap<u32, Vec<u16>> = BTreeMap::new();
    for operand in &references {
        let rva = operand - base;
        pages
            .entry(rva & !0xfff)
            .or_default()
            .push(0x3000 | (rva & 0xfff) as u16);
    }
    let mut cursor = reloc_offset;
    for (page, entries) in pages {
        put(&mut bytes, cursor, page);
        put(&mut bytes, cursor + 4, 8 + entries.len() as u32 * 2);
        cursor += 8;
        for entry in entries {
            bytes[cursor..cursor + 2].copy_from_slice(&entry.to_le_bytes());
            cursor += 2;
        }
    }
    put(&mut bytes, 0x124, (cursor - reloc_offset) as u32);
    references.sort_unstable();
    let raw = RawPe::parse(&bytes).unwrap();
    for anchor in &mut anchors {
        anchor.digest = context(&raw, &references, anchor.operand).unwrap();
    }
    (bytes, anchors, bindings)
}

#[test]
fn moved_bss_and_code_produce_identical_typed_startup() {
    let (bytes, anchors, _) = fixture(false, false);
    let (moved, _, expected) = fixture(true, false);
    let raw = RawPe::parse(&bytes).unwrap();
    let moved_raw = RawPe::parse(&moved).unwrap();
    let before = discover(&raw, &anchors).unwrap().products(&raw).unwrap();
    let schema = discover(&moved_raw, &anchors).unwrap();
    assert_eq!(schema.bindings(), expected);
    let after = schema.products(&moved_raw).unwrap();
    assert_eq!(before, after);
    let (process, mut activity) =
        process_runtime::startup_products(after, "-debugstuff -testmode").unwrap();
    assert_eq!(process.performance8b26cc().unwrap(), 2);
    assert_eq!(process.byte(Byte::Controller920888).unwrap(), 1);
    assert_eq!(
        process.byte(Byte::Media8fca98),
        Err(Error::MediaProbeUnavailable)
    );
    let frontend = activity.take_frontend_startup().unwrap();
    assert_eq!(frontend.pause.bytes, [0; 9]);
    assert_eq!(frontend.input.input_enabled, 1);
    assert_eq!(frontend.sound, 1);
    assert!(activity.take_frontend_startup().is_err());

    struct Session(crate::clock::Clock);
    impl SequenceSession for Session {
        fn clock_mut(&mut self) -> &mut crate::clock::Clock {
            &mut self.0
        }
    }
    let mut session = Session(crate::clock::Clock {
        calendar: [0; 5],
        timing: [0; 6],
    });
    process
        .start_sequence4b1800(&mut session, |_| Ok(()))
        .unwrap();
    process.set_performance8b26cc(-9).unwrap();
    let retained = process.clone();
    process.picking_write(PickingWrite::DisableAll).unwrap();
    process.world_controller_reset4c2b80().unwrap();
    process.world_reset_post_camera4b9eb1().unwrap();
    process.source_fresh_world().unwrap();
    assert_eq!(retained.byte(Byte::Debug8b23c5).unwrap(), 1);
    assert_eq!(retained.byte(Byte::Test8b23bc).unwrap(), 1);
    assert_eq!(retained.byte(Byte::Suppressed8b0700).unwrap(), 1);
    assert_eq!(retained.performance8b26cc().unwrap(), -9);

    let mut cells = schema.loader_cells(&moved_raw).unwrap();
    assert!(cells.read(expected[0].native.0, 1).is_err());
    cells.heap_allocation(0x7100_0000, 16).unwrap();
    assert!(cells.read(0x7100_0000, 1).is_err());
    cells.set_byte(0x7100_0000, 7).unwrap();
    assert_eq!(cells.byte(0x7100_0000).unwrap(), 7);
    assert!(cells.word(0x7100_0000).is_err());
}

#[test]
fn missing_ambiguous_nonzero_and_unmapped_loader_fields_fail() {
    let (bytes, anchors, _) = fixture(false, false);
    let (duplicate, _, _) = fixture(true, true);
    assert!(
        discover(&RawPe::parse(&duplicate).unwrap(), &anchors)
            .err()
            .unwrap()
            .contains("ambiguous")
    );
    let raw = RawPe::parse(&bytes).unwrap();
    let mut cells = discover(&raw, &anchors)
        .unwrap()
        .loader_cells(&raw)
        .unwrap();
    for &(address, len) in ROOTS {
        cells.set_byte(address + len - 1, 3).unwrap();
        assert!(LoaderProducts::read(&cells).is_err());
        cells.set_byte(address + len - 1, 0).unwrap();
    }
    let mut missing = bytes.clone();
    missing[0x400 + 10] ^= 1;
    assert!(discover(&RawPe::parse(&missing).unwrap(), &anchors).is_err());
    let mut bindings = discover(&raw, &anchors).unwrap().bindings;
    bindings[0].native = UserVa(0xffff_fffe);
    assert!(ProcessSchema::from_bindings(&raw, bindings).is_err());
    assert!(
        ProcessSchema::from_bindings(&raw, vec![])
            .unwrap()
            .products(&raw)
            .is_err()
    );
}

#[test]
fn loader_copy_zero_tail_boundary_and_aliases_are_checked() {
    let (mut bytes, _, _) = fixture(false, false);
    let raw_offset = bytes.len() - 64;
    bytes[raw_offset + 62] = 17;
    bytes[raw_offset + 63] = 23;
    let raw = RawPe::parse(&bytes).unwrap();
    let start = UserVa(raw.base().0 + 0x10000 + 62);
    let schema = ProcessSchema::from_bindings(
        &raw,
        vec![ProcessBinding {
            canonical: 0x700,
            native: start,
            len: 4,
        }],
    )
    .unwrap();
    assert_eq!(
        schema.loader_cells(&raw).unwrap().read(0x700, 4).unwrap(),
        [17, 23, 0, 0]
    );
    assert!(
        ProcessSchema::from_bindings(
            &raw,
            vec![
                ProcessBinding {
                    canonical: 0x700,
                    native: start,
                    len: 4
                },
                ProcessBinding {
                    canonical: 0x800,
                    native: start,
                    len: 1
                },
            ]
        )
        .is_err()
    );
    // BSS is required at its declared virtual extent, never arbitrary all-zero
    // storage fabricated to make a missing root pass.
    assert!(!raw.contains_virtual(UserVa(raw.base().0 + 0x30000), 1));
}

#[test]
fn known_code_survives_stripped_relocations_and_still_checks_fields() {
    let (mut bytes, _, fields) = fixture(false, false);
    let raw = RawPe::parse(&bytes).unwrap();
    let code = &raw.sections()[0];
    let layout = KnownCode {
        start: raw.base().0 + code.rva,
        len: code.raw.len,
        digest: Sha256::digest(raw.file_at(code.raw).unwrap()).into(),
        fields: fields
            .iter()
            .map(|field| field.native.0)
            .collect::<Vec<_>>()
            .try_into()
            .unwrap(),
    };
    bytes[0x96] |= 1;
    bytes[0x120..0x128].fill(0);
    let raw = RawPe::parse(&bytes).unwrap();
    assert!(raw.relocations().is_empty());
    let schema = known_layout(&raw, std::slice::from_ref(&layout))
        .unwrap()
        .unwrap();
    assert_eq!(schema.bindings(), fields);
    assert!(schema.products(&raw).is_ok());
    assert!(
        ProcessSchema::discover(&raw)
            .unwrap_err()
            .contains("no base relocations")
    );
    let invalid = KnownCode {
        fields: [0xffff_fffe; 22],
        ..layout
    };
    assert!(known_layout(&raw, &[invalid]).is_err());
    bytes[0x400] ^= 1;
    let changed = RawPe::parse(&bytes).unwrap();
    assert!(
        known_layout(&changed, std::slice::from_ref(&layout))
            .unwrap()
            .is_none()
    );
}

#[test]
fn relocation_stripped_unknown_image_starts_with_loader_zero_fill() {
    let (mut bytes, _, _) = fixture(true, false);
    bytes[0x96] |= 1;
    bytes[0x120..0x128].fill(0);
    let raw = RawPe::parse(&bytes).unwrap();
    assert!(raw.relocations().is_empty());
    assert!(ProcessSchema::discover(&raw).is_err());
    let (process, mut activity) = process_runtime::startup(&bytes, "-debugstuff").unwrap();
    assert_eq!(process.byte(Byte::Debug8b23c5).unwrap(), 1);
    assert_eq!(process.performance8b26cc().unwrap(), 2);
    assert_eq!(
        activity.take_frontend_startup().unwrap().pause.bytes,
        [0; 9]
    );
}

#[test]
fn missing_or_ambiguous_references_degrade_but_found_nonzero_fields_fail() {
    let (mut bytes, anchors, fields) = fixture(false, false);
    // Invalidate one context while the other fields remain discoverable.
    bytes[0x400 + 10] ^= 1;
    let raw = RawPe::parse(&bytes).unwrap();
    assert!(discover(&raw, &anchors).is_err());
    assert!(startup_loader_with(&raw, &[], &anchors).is_ok());
    let (duplicate, anchors_duplicate, _) = fixture(false, true);
    assert!(
        startup_loader_with(&RawPe::parse(&duplicate).unwrap(), &[], &anchors_duplicate).is_ok()
    );
    // Put a different, still-located field in initialized writable storage.
    // A missing root must never conceal an observed nonzero preimage.
    let section = 0x178 + 40;
    let data_offset = u32::from_le_bytes(bytes[section + 20..section + 24].try_into().unwrap());
    bytes.resize(data_offset as usize + 0x10000, 0);
    put(&mut bytes, section + 16, 0x10000);
    let raw = RawPe::parse(&bytes).unwrap();
    let offset = raw.file_offset(fields[1].native, 1).unwrap().0;
    bytes[offset] = 1;
    let error = startup_loader_with(&RawPe::parse(&bytes).unwrap(), &[], &anchors).unwrap_err();
    assert!(error.contains("unexpected process loader preimage 008b23c5"));
}

#[test]
#[ignore = "requires supplied 1.4 executable; read-only source, in-memory code-context modification"]
fn original_modified_v14_context_still_starts() {
    let mut bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let raw = RawPe::parse(&bytes).unwrap();
    let expected = startup_loader(&raw).unwrap();
    let offset = raw
        .file_offset(UserVa(contexts::ANCHORS[0].operand - PREFIX), 1)
        .unwrap()
        .0;
    bytes[offset] ^= 1;
    let modified = RawPe::parse(&bytes).unwrap();
    assert!(ProcessSchema::discover(&modified).is_err());
    assert_eq!(startup_loader(&modified).unwrap(), expected);
    assert!(process_runtime::startup(&bytes, "").is_ok());
    let pe = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
    bytes[pe + 22] |= 1;
    let directory = pe + 24 + 96 + 5 * 8;
    bytes[directory..directory + 8].fill(0);
    let stripped = RawPe::parse(&bytes).unwrap();
    assert!(stripped.relocations().is_empty());
    assert_eq!(startup_loader(&stripped).unwrap(), expected);
    assert!(process_runtime::startup(&bytes, "").is_ok());
}

#[test]
fn context_minimum_excludes_padding_and_masked_operands() {
    let (mut bytes, anchors, _) = fixture(false, false);
    let operand = anchors[0].operand;
    let references: Vec<_> = RawPe::parse(&bytes)
        .unwrap()
        .relocations()
        .iter()
        .map(|relocation| relocation.address.0)
        .collect();
    for padding in [0x00, 0x90, 0xcc] {
        for effective_len in [63, 64] {
            // Authored context: the relocation's four bytes are deliberately
            // non-padding too, but must not contribute to the minimum.
            bytes[0x400..0x400 + WINDOW].fill(padding);
            bytes[0x400..0x400 + effective_len].fill(0x31);
            bytes[0x400 + PREFIX as usize..0x404 + PREFIX as usize].fill(0x31);
            let raw = RawPe::parse(&bytes).unwrap();
            assert_eq!(
                context(&raw, &references, operand).is_some(),
                effective_len == 64,
                "padding {padding:02x}, effective length {effective_len}"
            );
        }
    }
    for effective_len in [62, 63] {
        bytes[0x400..0x400 + WINDOW].fill(0xcc);
        bytes[0x400..0x400 + effective_len].fill(0x31);
        // A relative call contributes its opcode, but not its displacement.
        bytes[0x400 + 100] = 0xe8;
        bytes[0x400 + 101..0x400 + 105].fill(0x31);
        assert_eq!(
            context(&RawPe::parse(&bytes).unwrap(), &references, operand).is_some(),
            effective_len == 63
        );
    }
}

#[test]
#[ignore = "requires supplied 1.0, 1.2, 1.3 and 1.4 executables"]
fn original_contexts_have_unique_references() {
    for key in ["EXE_10", "EXE_12", "EXE_13", "EXE"] {
        let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
        let raw = RawPe::parse(&bytes).unwrap();
        let references: Vec<_> = raw
            .relocations()
            .iter()
            .map(|relocation| relocation.address.0)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut matches: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for &operand in &references {
            if let Some(digest) = context(&raw, &references, operand) {
                matches.entry(digest).or_default().push(operand);
            }
        }
        let known = known_layout(&raw, contexts::KNOWN_CODE).unwrap();
        let fields = reference_candidates(&raw, ROOTS, contexts::ANCHORS).unwrap();
        assert!(fields.iter().all(|candidates| candidates.len() <= 1));
        let schema = known.unwrap_or_else(|| panic!("{key}: no reviewed code layout"));
        // The contexts find every root of 1.3 and 1.4. On 1.0 and 1.2 they find
        // some, and whatever they find must be what the layout records.
        let partial = matches!(key, "EXE_10" | "EXE_12");
        let mut found = 0;
        for (candidates, binding) in fields.iter().zip(schema.bindings()) {
            if !partial || !candidates.is_empty() {
                assert_eq!(candidates, &BTreeSet::from([binding.native.0]), "{key}");
                found += 1;
            }
        }
        assert!(
            found >= if partial { 8 } else { ROOTS.len() },
            "{key}: {found}"
        );
        let image = crate::pe::PeImage::parse(&bytes).unwrap();
        let store = crate::executable::game_data::extract(&image, Default::default()).unwrap();
        let startup = crate::game_data::process::STARTUP;
        assert!(store.get(startup).is_ok(), "{key}");
        assert!(
            !startup_loader_status(&raw).unwrap().1,
            "{key}: startup resolved, not filled in"
        );
        eprintln!("process roots {key}: {fields:?}");
        for anchor in contexts::ANCHORS {
            let operands = matches.get(&anchor.digest).cloned().unwrap_or_default();
            if anchor.root == 10 {
                assert_eq!(operands.len(), 1, "{key}: required context must match");
            }
            if key == "EXE" {
                assert!(
                    operands.contains(&anchor.operand),
                    "every anchor must pass the minimum"
                );
            }
        }
    }
}

#[test]
fn named_startup_outlives_executable_and_keeps_owner_lifetime() {
    use crate::game_data::process::{FONT_SELECTOR, STARTUP};
    let bytes = crate::process_runtime::synthetic_loader();
    let store = crate::executable::game_data::extract(
        &crate::pe::PeImage::parse(&bytes).unwrap(),
        Default::default(),
    )
    .unwrap();
    drop(bytes);
    let (handle, mut activity) =
        crate::process_runtime::startup_from_data(&store, "-debugstuff").unwrap();
    let alias = handle.clone();
    handle.set_performance8b26cc(37).unwrap();
    assert_eq!(alias.performance8b26cc().unwrap(), 37);
    assert!(activity.take_frontend_startup().is_ok());
    assert!(activity.take_frontend_startup().is_err());
    assert!(store.get(STARTUP).is_ok());
    assert_eq!(
        store.get(FONT_SELECTOR).unwrap(),
        &crate::gameplay_values::process::FONT_SELECTOR
    );
    let before = store.capabilities().snapshot();
    assert_eq!(
        before
            .iter()
            .filter(|row| row.feature == "Process startup" && row.degraded())
            .count(),
        1
    );
    assert!(store.require_city("unrelated_city").is_ok());
}
