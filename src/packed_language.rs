//! Packed language tables (an `.off` file of u16 row lengths and a `.bin` file
//! of row bytes), as the original's text resources (native 4c1380) hold them.
//! The `test_*` functions are fixtures for the binary's tests.
use crate::content_path::ContentPath as _;
use crate::executable::text::{NativeTextRow, TextKey, TextNamespace};
use std::{collections::BTreeMap, fs, ops::Range, path::Path};

/// All row references are IDs re-resolved through this one current allocation.
/// Neither a copied alphabet nor cached row slices survive a board replacement.
#[derive(Clone, Debug)]
pub struct PackedLanguage {
    bytes: Vec<u8>,
    ranges: Vec<Range<usize>>,
    neutral: Vec<u8>,
    fallbacks: BTreeMap<u32, Vec<u8>>,
    namespace: TextNamespace,
}
impl PackedLanguage {
    pub(crate) fn source_namespace(&self) -> &TextNamespace {
        &self.namespace
    }
    /// Factored existing menu/tooltip/result parser: OFF contains u16 lengths.
    pub fn parse(off: &[u8], bytes: Vec<u8>) -> Result<Self, String> {
        let namespace = TextNamespace::for_bank(off, &bytes, off.len() / 2);
        Self::parse_with_namespace(off, bytes, namespace)
    }

    /// 4922e0 reads board-local rows before projecting the selected board into
    /// the main language suffix. A valid board is not an incomplete UI bank.
    pub fn parse_board(off: &[u8], bytes: Vec<u8>) -> Result<Self, String> {
        let namespace = TextNamespace::board_local(off, &bytes);
        Self::parse_with_namespace(off, bytes, namespace)
    }

    /// Attach runtime products of validated semantic field/registration readers.
    /// Native IDs must never enter the canonical lookup path directly.
    pub fn parse_with_namespace(
        off: &[u8],
        bytes: Vec<u8>,
        namespace: TextNamespace,
    ) -> Result<Self, String> {
        if !off.len().is_multiple_of(2) {
            return Err("packed language: incomplete OFF length".into());
        }
        let mut at = 0usize;
        let mut ranges = Vec::new();
        for n in off.as_chunks::<2>().0 {
            let end = at
                .checked_add(usize::from(u16::from_le_bytes(*n)))
                .ok_or("packed language: length overflow")?;
            bytes
                .get(at..end)
                .ok_or("packed language: row outside BIN")?;
            ranges.push(at..end);
            at = end;
        }
        if at != bytes.len() {
            return Err("packed language: OFF lengths do not cover BIN".into());
        }
        if ranges.is_empty() {
            return Err("packed language: missing character-map row0".into());
        }
        if !namespace.accepts(off, &bytes) {
            return Err("text namespace belongs to a different bank extent".into());
        }
        if !namespace.complete_or(|id| crate::engine_wording::label_for_row(id).is_some()) {
            crate::content_notice::once(
                crate::content_notice::Feature::Labels,
                "Some supplied language labels have no validated canonical identity; using neutral text.",
            );
        }
        let map = &bytes[ranges[0].clone()];
        let neutral = neutral_label(map);
        let fallbacks = crate::engine_wording::ROW_LABELS
            .iter()
            .map(|&(id, text)| (id, encode_label(map, text)))
            .collect();
        Ok(Self {
            bytes,
            ranges,
            neutral,
            fallbacks,
            namespace,
        })
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        Self::load_with(path, Self::parse)
    }
    pub fn load_board(path: &Path) -> Result<Self, String> {
        Self::load_with(path, Self::parse_board)
    }
    fn load_with(
        path: &Path,
        parse: fn(&[u8], Vec<u8>) -> Result<Self, String>,
    ) -> Result<Self, String> {
        let read = |extension| {
            let named = path.with_extension(extension);
            let p = match (named.parent(), named.file_name()) {
                (Some(folder), Some(name)) => folder.content_join(name),
                _ => named,
            };
            fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))
        };
        parse(&read("off")?, read("bin")?).map_err(|e| format!("{}: {e}", path.display()))
    }
    /// Install a role relationship decoded from this installation's source
    /// data, before installing a board. Conflicting producers make the key
    /// unavailable, never first-wins. Board projection retires source row IDs.
    pub fn bind(&mut self, key: TextKey, row: NativeTextRow) -> Result<(), String> {
        self.namespace.bind(key, row)
    }
    pub fn row(&self, id: u32) -> Result<&[u8], String> {
        // Native identifiers are signed integers. Negative/sentinel bit
        // patterns are malformed metadata, not absent optional labels.
        if id > i32::MAX as u32 {
            return Err(format!("actual language identifier{id} is negative"));
        }
        match self
            .namespace
            .native_row(TextKey(id))
            .and_then(|row| self.ranges.get(row.0 as usize))
        {
            Some(range) => Ok(&self.bytes[range.clone()]),
            None => {
                if let Some(fallback) = self.fallbacks.get(&id) {
                    return Ok(fallback);
                }
                crate::content_notice::once(
                    crate::content_notice::Feature::Labels,
                    "A label's canonical identity is unavailable in the supplied language bank; using neutral text.",
                );
                Ok(&self.neutral)
            }
        }
    }

    pub fn row_range(&self, id: u32) -> Result<Range<usize>, String> {
        self.namespace
            .native_row(TextKey(id))
            .and_then(|row| self.ranges.get(row.0 as usize))
            .cloned()
            .ok_or_else(|| format!("language range{id} absent"))
    }
    pub fn rows(&self) -> Vec<&[u8]> {
        (0..self.row_count())
            .map(|id| {
                let id = id as u32;
                self.namespace
                    .native_row(TextKey(id))
                    .and_then(|row| self.ranges.get(row.0 as usize))
                    .map(|r| &self.bytes[r.clone()])
                    .or_else(|| self.fallbacks.get(&id).map(Vec::as_slice))
                    .unwrap_or(self.neutral.as_slice())
            })
            .collect()
    }
    pub fn row_count(&self) -> usize {
        self.namespace.key_count()
    }
    pub fn native_row_count(&self) -> usize {
        self.ranges.len()
    }
    /// Explicit native access is for typed source-data adapters only.
    pub fn native_row(&self, row: NativeTextRow) -> Option<&[u8]> {
        self.ranges
            .get(row.0 as usize)
            .map(|r| &self.bytes[r.clone()])
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    ///4922e0/4e6ef0 skips board row0 and replaces the suffix at2242.
    /// A shorter supplied bank is valid. Extend missing presentation rows with
    /// an engine-owned label; numeric ID translation belongs to the executable
    /// adapter and is deliberately not inferred from a bank's length.
    pub fn overlay(&mut self, start: u32, board: &Self) -> Result<(), String> {
        let mut rows: Vec<_> = self.rows().into_iter().map(<[u8]>::to_vec).collect();
        overlay_rows(&mut rows, start as usize, board)?;
        let off = rows
            .iter()
            .map(|r| u16::try_from(r.len()).map(u16::to_le_bytes))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "board label exceeds OFF row limit")?
            .concat();
        // The output is already projected into canonical order. Re-discovering
        // its file identity would discard bindings after every board switch.
        *self =
            Self::parse_with_namespace(&off, rows.concat(), TextNamespace::identity(rows.len()))?;
        Ok(())
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_rows(rows: Vec<Vec<u8>>) -> Self {
        let off = rows
            .iter()
            .flat_map(|r| u16::try_from(r.len()).unwrap().to_le_bytes())
            .collect::<Vec<_>>();
        Self::parse_with_namespace(&off, rows.concat(), TextNamespace::identity(rows.len()))
            .unwrap()
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_replace(&mut self, id: u32, row: Vec<u8>) {
        let mut rows = self
            .rows()
            .into_iter()
            .map(<[u8]>::to_vec)
            .collect::<Vec<_>>();
        rows[id as usize] = row;
        *self = Self::test_rows(rows);
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn load_with_offset_runs(
        path: &Path,
        keys: usize,
        runs: &[(u32, u32, u32)],
    ) -> Result<Self, String> {
        let read = |extension| {
            let named = path.with_extension(extension);
            let p = match (named.parent(), named.file_name()) {
                (Some(folder), Some(name)) => folder.content_join(name),
                _ => named,
            };
            fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))
        };
        let off = read("off")?;
        let bin = read("bin")?;
        let namespace = TextNamespace::from_offset_runs(keys, &off, &bin, runs)?;
        Self::parse_with_namespace(&off, bin, namespace)
            .map_err(|e| format!("{}: {e}", path.display()))
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_byte(&mut self, at: usize, value: u8) {
        self.bytes[at] = value;
    }
}

/// Shared by the retained packed bank and frontend-owned presentation copies.
pub fn overlay_rows(
    rows: &mut Vec<Vec<u8>>,
    start: usize,
    board: &PackedLanguage,
) -> Result<(), String> {
    if start == 0 || start > rows.len() {
        return Err("board language: destination range".into());
    }
    let added = board.row_count().saturating_sub(1);
    let end = start
        .checked_add(added)
        .ok_or("board language: row count overflow")?;
    if end != rows.len() {
        crate::content_notice::once(
            crate::content_notice::Feature::BoardLanguage,
            "Board language has a different suffix length; absent labels use neutral text.",
        );
    }
    let neutral = neutral_label(&rows[0]);
    rows.resize_with(rows.len().max(end), || neutral.clone());
    for (i, row) in rows.iter_mut().enumerate().skip(start) {
        *row = board
            .namespace
            .native_row(TextKey((i - start + 1) as u32))
            .and_then(|r| board.native_row(r))
            .map(<[u8]>::to_vec)
            .unwrap_or_else(|| neutral.clone());
    }
    Ok(())
}
/// Encode plain ASCII text through the user's character map, never assuming
/// ASCII bytes are glyph indices. Characters outside printable ASCII or absent
/// from an incomplete alphabet fall back to its '?' glyph.
fn encode_label(map: &[u8], text: &str) -> Vec<u8> {
    let fallback = map.get(usize::from(b'?' - 32)).copied().unwrap_or(0);
    text.bytes()
        .map(|b| {
            b.checked_sub(32)
                .and_then(|index| map.get(usize::from(index)).copied())
                .unwrap_or(fallback)
        })
        .collect()
}

fn neutral_label(map: &[u8]) -> Vec<u8> {
    encode_label(map, "Unavailable")
}

#[cfg(test)]
mod namespace_tests {
    use super::*;

    fn encoded(rows: &[&[u8]]) -> (Vec<u8>, Vec<u8>) {
        (
            rows.iter()
                .flat_map(|r| (r.len() as u16).to_le_bytes())
                .collect(),
            rows.concat(),
        )
    }

    #[test]
    fn board_local_rows_overlay_without_an_unrecognized_ui_bank_notice() {
        use crate::executable::notice::Report;
        for labels in [1, 4] {
            let report = Report::default();
            let _scope = report.enter();
            let alphabet: Vec<u8> = (0..95).collect();
            let mut rows = vec![alphabet.clone()];
            rows.extend((0..labels).map(|_| b"Invented board label".to_vec()));
            let references: Vec<_> = rows.iter().map(Vec::as_slice).collect();
            let (off, bin) = encoded(&references);
            let board = PackedLanguage::parse_board(&off, bin.clone()).unwrap();
            let mut base_rows = vec![alphabet, b"Keep this row".to_vec()];
            base_rows.extend((0..labels).map(|_| b"Old label".to_vec()));
            let mut base = PackedLanguage::test_rows(base_rows);
            base.overlay(2, &board).unwrap();
            assert_eq!(base.row(1).unwrap(), b"Keep this row");
            for index in 0..labels {
                assert_eq!(base.row(2 + index).unwrap(), b"Invented board label");
            }
            assert!(report.notices().is_empty());
            // An unrecognized main UI bank still reports its weaker mapping.
            PackedLanguage::parse(&off, bin).unwrap();
            assert_eq!(report.notices().len(), 1);
            assert_eq!(report.notices()[0].feature, "Labels");
        }
    }

    #[test]
    fn semantic_bindings_handle_inserted_deleted_and_repeated_native_rows() {
        // Invented role decoder products: the second canonical label is absent,
        // the third moved past inserted/repeated labels. Equal text has no role.
        let rows: &[&[u8]] = &[b"alphabet", b"inserted", b"north", b"north", b"south"];
        let (off, bin) = encoded(rows);
        let mut namespace = TextNamespace::unresolved(4, &off, &bin);
        namespace.bind(TextKey(0), NativeTextRow(0)).unwrap();
        namespace.bind(TextKey(1), NativeTextRow(2)).unwrap();
        namespace.bind(TextKey(3), NativeTextRow(4)).unwrap();
        let bank = PackedLanguage::parse_with_namespace(&off, bin, namespace).unwrap();
        assert_eq!(bank.row(1).unwrap(), b"north");
        assert_eq!(bank.row(3).unwrap(), b"south");
        assert_eq!(bank.row(2).unwrap(), bank.row(999).unwrap());
        assert_eq!(bank.rows()[3], b"south");
        assert_eq!(bank.row_range(3).unwrap(), 26..31);
        assert_eq!(bank.native_row(NativeTextRow(1)).unwrap(), b"inserted");
        assert_eq!(bank.native_row_count(), 5);
        assert_eq!(bank.row_count(), 4);
    }

    #[test]
    fn conflicting_bindings_stay_unavailable_and_invalid_rows_are_rejected() {
        let (off, bin) = encoded(&[b"map", b"one", b"two"]);
        let mut namespace = TextNamespace::unresolved(3, &off, &bin);
        namespace.bind(TextKey(1), NativeTextRow(1)).unwrap();
        namespace.bind(TextKey(1), NativeTextRow(1)).unwrap();
        assert_eq!(namespace.native_row(TextKey(1)), Some(NativeTextRow(1)));
        namespace.bind(TextKey(1), NativeTextRow(2)).unwrap();
        namespace.bind(TextKey(1), NativeTextRow(1)).unwrap();
        assert_eq!(namespace.native_row(TextKey(1)), None);
        assert!(namespace.bind(TextKey(2), NativeTextRow(3)).is_err());
        assert!(namespace.bind(TextKey(3), NativeTextRow(1)).is_err());
        assert!(namespace.bind(TextKey(2), NativeTextRow(u32::MAX)).is_err());
        let bank = PackedLanguage::parse_with_namespace(&off, bin.clone(), namespace).unwrap();
        assert_eq!(bank.row(1).unwrap(), bank.row(999).unwrap());
        assert!(bank.row_range(1).is_err());
        assert!(
            PackedLanguage::parse_with_namespace(
                &off,
                bin,
                TextNamespace::unresolved(3, &off, b"different")
            )
            .is_err()
        );
    }

    #[test]
    fn same_count_unknown_bank_retains_all_existing_labels() {
        let rows: Vec<Vec<u8>> = (0..crate::executable::text::UI_TEXT_KEYS)
            .map(|i| format!("invented label {i}").into_bytes())
            .collect();
        let off: Vec<_> = rows
            .iter()
            .flat_map(|r| (r.len() as u16).to_le_bytes())
            .collect();
        let bank = PackedLanguage::parse(&off, rows.concat()).unwrap();
        let projected = bank.rows();
        for (id, expected) in rows.iter().enumerate() {
            assert_eq!(bank.row(id as u32).unwrap(), expected);
            assert_eq!(projected[id], expected);
        }
    }

    #[test]
    fn unknown_short_and_long_banks_preserve_rows_and_structural_bindings_can_override() {
        for count in [1, 3, 2428, 2440, 2450] {
            // Format directives/repeated row shapes alone do not identify a role.
            let rows: Vec<Vec<u8>> = (0..count)
                .map(|i| format!("value %i {i}").into_bytes())
                .collect();
            let off: Vec<_> = rows
                .iter()
                .flat_map(|r| (r.len() as u16).to_le_bytes())
                .collect();
            let mut bank = PackedLanguage::parse(&off, rows.concat()).unwrap();
            assert_eq!(
                bank.rows(),
                rows.iter().map(Vec::as_slice).collect::<Vec<_>>()
            );
            assert_eq!(bank.row_count(), count);
            let mut at = 0;
            for (id, row) in rows.iter().enumerate() {
                assert_eq!(bank.row_range(id as u32).unwrap(), at..at + row.len());
                at += row.len();
            }
            if count < 3 {
                continue;
            }
            bank.bind(TextKey(1), NativeTextRow(2)).unwrap();
            assert_eq!(bank.row(1).unwrap(), rows[2]);
            bank.bind(TextKey(1), NativeTextRow(1)).unwrap();
            assert_eq!(bank.row(1).unwrap(), bank.neutral);
            assert_eq!(bank.row(2).unwrap(), rows[2]);
        }
    }

    #[test]
    fn unknown_board_retains_supplied_suffix_and_prefix_bindings() {
        let mut base =
            PackedLanguage::test_rows(vec![b"map".to_vec(), b"keep".to_vec(), b"old".to_vec()]);
        let (off, bin) = encoded(&[b"map", b"new", b"inserted"]);
        let board = PackedLanguage::parse(&off, bin).unwrap();
        base.overlay(2, &board).unwrap();
        assert_eq!(base.row_count(), 4);
        assert_eq!(base.row(1).unwrap(), b"keep");
        assert_eq!(base.row(2).unwrap(), b"new");
        assert_eq!(base.row(3).unwrap(), b"inserted");
        assert!(base.bind(TextKey(1), NativeTextRow(1)).is_err());
        let mut copy = vec![b"map".to_vec(), b"keep".to_vec(), b"old".to_vec()];
        overlay_rows(&mut copy, 2, &board).unwrap();
        assert_eq!(
            copy,
            base.rows().iter().map(|r| r.to_vec()).collect::<Vec<_>>()
        );
    }

    fn check_positional_bank(path: &Path) {
        let off = fs::read(path.with_extension("off")).unwrap();
        let bin = fs::read(path.with_extension("bin")).unwrap();
        let mut bank = PackedLanguage::parse(&off, bin.clone()).unwrap();
        assert_eq!(bank.native_row_count(), off.len() / 2);
        assert_eq!(bank.row_count(), off.len() / 2);
        let projected = bank.rows();
        let mut at = 0;
        for (id, n) in off.as_chunks::<2>().0.iter().enumerate() {
            let end = at + usize::from(u16::from_le_bytes(*n));
            // Report identities only: failing tests must not print supplied text.
            assert!(bank.row(id as u32).unwrap() == &bin[at..end], "key {id}");
            assert!(projected[id] == &bin[at..end], "vector key {id}");
            assert_eq!(bank.row_range(id as u32).unwrap(), at..end);
            at = end;
        }
        assert_eq!(at, bin.len());
        drop(projected);
        // Board projection must retain every prefix row and use each supplied
        // suffix row, even when board row counts differ from the default bank.
        for count in [1, 3, 210] {
            let rows: Vec<Vec<u8>> = (0..count)
                .map(|id| format!("invented board {id}").into_bytes())
                .collect();
            let board_off: Vec<_> = rows
                .iter()
                .flat_map(|r| (r.len() as u16).to_le_bytes())
                .collect();
            let board = PackedLanguage::parse(&board_off, rows.concat()).unwrap();
            let mut expected: Vec<_> = bank.rows().iter().map(|r| r.to_vec()).collect();
            let start = 2242;
            let neutral = neutral_label(&expected[0]);
            expected.resize_with(expected.len().max(start + count - 1), || neutral.clone());
            for (id, row) in expected.iter_mut().enumerate().skip(start) {
                *row = rows
                    .get(id - start + 1)
                    .cloned()
                    .unwrap_or_else(|| neutral.clone());
            }
            let mut frontend_copy: Vec<_> = bank.rows().iter().map(|r| r.to_vec()).collect();
            overlay_rows(&mut frontend_copy, start, &board).unwrap();
            bank.overlay(start as u32, &board).unwrap();
            assert!(frontend_copy == expected, "frontend board count {count}");
            assert!(
                bank.rows()
                    .iter()
                    .copied()
                    .eq(expected.iter().map(Vec::as_slice)),
                "retained board count {count}"
            );
        }
    }

    #[test]
    #[ignore = "requires LANGUAGE"]
    fn supplied_canonical_bank_retains_every_row_byte() {
        check_positional_bank(&crate::fixtures::path("LANGUAGE").join("tycoon"));
    }

    #[test]
    #[ignore = "requires PROMPT_LANGUAGE_EURO1 and PROMPT_LANGUAGE_EURO2"]
    fn supplied_locale_banks_retain_rows_ranges_and_board_overlays() {
        let mut checked = 0;
        for fixture in ["PROMPT_LANGUAGE_EURO1", "PROMPT_LANGUAGE_EURO2"] {
            for entry in fs::read_dir(crate::fixtures::path(fixture)).unwrap() {
                let base = entry.unwrap().path().join("tycoon");
                if base.with_extension("off").is_file() {
                    check_positional_bank(&base);
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 11);
    }

    fn check_older_bank(
        bank: &PackedLanguage,
        expected_native_count: usize,
        expected_missing: usize,
    ) {
        let off = fs::read(crate::fixtures::path("LANGUAGE_OFF")).unwrap();
        let bin = fs::read(crate::fixtures::path("LANGUAGE_BIN")).unwrap();
        let canonical = PackedLanguage::parse(&off, bin).unwrap();
        assert_eq!(bank.native_row_count(), expected_native_count);
        assert_eq!(bank.row_count(), canonical.row_count());
        let mut missing = 0;
        let revised = [(1265, 1263), (1345, 1343), (1347, 1345), (1372, 1370)];
        for id in 0..canonical.row_count() as u32 {
            if bank.row_range(id).is_err() {
                missing += 1;
                let expected = bank.fallbacks.get(&id).unwrap_or(&bank.neutral);
                assert!(
                    bank.row(id).unwrap() == expected.as_slice(),
                    "missing key {id}"
                );
            } else if expected_native_count == 2428 && revised.iter().any(|&(key, _)| key == id) {
                let (_, native) = revised.iter().find(|&&(key, _)| key == id).unwrap();
                // Four bounded one-row revisions, confirmed between unchanged
                // neighboring rows. Retain the user's earlier wording.
                assert!(
                    bank.row(id).unwrap() == bank.native_row(NativeTextRow(*native)).unwrap(),
                    "revised key {id}"
                );
                assert_eq!(
                    bank.row(id)
                        .unwrap()
                        .len()
                        .abs_diff(canonical.row(id).unwrap().len()),
                    1
                );
            } else {
                assert!(
                    bank.row(id).unwrap() == canonical.row(id).unwrap(),
                    "mapped key {id}"
                );
            }
        }
        assert_eq!(missing, expected_missing);
    }

    /// Every `<group>/language/<code>` bank of a patch payload, by "group/code".
    fn payload_banks(fixture: &str) -> Vec<(String, std::path::PathBuf)> {
        let mut banks = Vec::new();
        for group in ["US", "EURO1", "EURO2"] {
            let languages = crate::fixtures::path(fixture).join(group).join("language");
            let Ok(entries) = fs::read_dir(&languages) else {
                continue;
            };
            for entry in entries {
                let folder = entry.unwrap().path();
                let name = format!("{group}/{}", folder.file_name().unwrap().to_string_lossy());
                banks.push((name, folder.join("tycoon")));
            }
        }
        banks.sort();
        banks
    }

    fn load_without_notices(base: &Path) -> PackedLanguage {
        use crate::executable::notice::Report;
        let report = Report::default();
        let _scope = report.enter();
        let bank = PackedLanguage::load(base).unwrap();
        assert!(report.notices().is_empty(), "{:?}", report.notices());
        bank
    }

    #[test]
    #[ignore = "requires PATCH12_PAYLOAD and PATCH13_PAYLOAD"]
    fn every_language_of_the_v12_patch_resolves_like_its_v13_bank() {
        use crate::executable::notice::Report;
        let v13 = payload_banks("PATCH13_PAYLOAD");
        let mut checked = 0;
        for (name, base) in payload_banks("PATCH12_PAYLOAD") {
            let bank = load_without_notices(&base);
            let canonical = load_without_notices(&v13.iter().find(|(n, _)| *n == name).unwrap().1);
            assert_eq!(bank.native_row_count(), 2440, "{name}");
            assert_eq!(canonical.native_row_count(), 2449, "{name}");
            let mut missing = Vec::new();
            for id in 0..canonical.row_count() as u32 {
                if bank.row_range(id).is_err() {
                    missing.push(id);
                    // Absent rows read as the engine's own wording, never a
                    // row of the bank (the multiplayer caption is one of them).
                    assert!(
                        bank.row(id).unwrap() == bank.fallbacks.get(&id).unwrap().as_slice(),
                        "{name} missing key {id}"
                    );
                } else {
                    assert!(
                        bank.row(id).unwrap() == canonical.row(id).unwrap(),
                        "{name} key {id}"
                    );
                }
            }
            assert_eq!(missing, (2231..=2240).collect::<Vec<_>>(), "{name}");
            // A board with the standard suffix length projects without the
            // 'Board labels' notice.
            let rows: Vec<Vec<u8>> = (0..208)
                .map(|i| format!("board {i}").into_bytes())
                .collect();
            let off: Vec<u8> = rows
                .iter()
                .flat_map(|r| (r.len() as u16).to_le_bytes())
                .collect();
            let report = Report::default();
            let _scope = report.enter();
            let board = PackedLanguage::parse_board(&off, rows.concat()).unwrap();
            let mut with_board = bank.clone();
            with_board.overlay(2242, &board).unwrap();
            assert!(
                report.notices().is_empty(),
                "{name}: {:?}",
                report.notices()
            );
            checked += 1;
        }
        assert_eq!(checked, 11);
    }

    #[test]
    #[ignore = "requires PATCH13_PAYLOAD and PATCH14_PAYLOAD"]
    fn v13_and_v14_patch_banks_keep_their_positional_layout() {
        let mut checked = 0;
        for fixture in ["PATCH13_PAYLOAD", "PATCH14_PAYLOAD"] {
            for (name, base) in payload_banks(fixture) {
                let bank = load_without_notices(&base);
                let bin = fs::read(base.with_extension("bin")).unwrap();
                assert_eq!(bank.native_row_count(), 2449, "{fixture} {name}");
                assert_eq!(bank.row_count(), 2449, "{fixture} {name}");
                for id in 0..2449u32 {
                    assert!(
                        bank.row(id).unwrap() == &bin[bank.row_range(id).unwrap()],
                        "{fixture} {name} key {id}"
                    );
                    assert_eq!(
                        bank.source_namespace().native_row(TextKey(id)),
                        Some(NativeTextRow(id)),
                        "{fixture} {name} key {id}"
                    );
                }
                checked += 1;
            }
        }
        assert_eq!(checked, 11 + 12);
    }

    #[test]
    #[ignore = "requires VOTING_OLD_LANGUAGE and LANGUAGE_OFF/BIN"]
    fn supplied_disc_bank_resolves_all_present_labels() {
        let root = crate::fixtures::path("VOTING_OLD_LANGUAGE");
        let bank = PackedLanguage::load(&root.join("tycoon")).unwrap();
        check_older_bank(&bank, 2428, 21);
    }

    #[test]
    #[ignore = "requires TEXT_V12_LANGUAGE and LANGUAGE_OFF/BIN"]
    fn supplied_v12_bank_resolves_all_present_labels() {
        let root = crate::fixtures::path("TEXT_V12_LANGUAGE");
        let bank = PackedLanguage::load(&root.join("tycoon")).unwrap();
        check_older_bank(&bank, 2440, 10);
    }
}

#[cfg(test)]
mod older_content_tests {
    use super::*;
    #[test]
    fn shorter_banks_and_board_suffixes_keep_rows_and_use_owned_labels() {
        let mut base =
            PackedLanguage::test_rows(vec![(0..95).collect(), b"kept".to_vec(), b"old".to_vec()]);
        let board = PackedLanguage::test_rows(vec![vec![], b"new".to_vec(), b"extra".to_vec()]);
        base.overlay(2, &board).unwrap();
        assert_eq!(base.row(1).unwrap(), b"kept");
        assert_eq!(base.row(2).unwrap(), b"new");
        assert_eq!(base.row(3).unwrap(), b"extra");
        assert_eq!(
            base.row(999).unwrap(),
            neutral_label(&(0..95).collect::<Vec<_>>())
        );
        let short = PackedLanguage::test_rows(vec![vec![], b"replacement".to_vec()]);
        base.overlay(2, &short).unwrap();
        assert_eq!(base.row(3).unwrap(), base.row(999).unwrap());
        assert!(base.row(u32::MAX).is_err());
        assert!(base.overlay(0, &short).is_err());
        assert!(base.overlay(99, &short).is_err());
        assert!(PackedLanguage::parse(&[2, 0], vec![0]).is_err());
    }

    #[test]
    fn load_with_offset_runs_resolves_deleted_rows_and_preserves_identity() {
        let write_bank = |dir: &Path, rows: &[Vec<u8>]| {
            let off: Vec<u8> = rows
                .iter()
                .flat_map(|r| u16::try_from(r.len()).unwrap().to_le_bytes())
                .collect();
            fs::write(dir.join("tycoon.off"), off).unwrap();
            fs::write(dir.join("tycoon.bin"), rows.concat()).unwrap();
        };

        let alphabet: Vec<u8> = (0..95).collect();
        let shifted_dir = tempfile::tempdir().unwrap();
        let mut shifted_rows = vec![alphabet.clone()];
        shifted_rows.extend((1..1685).map(|i| format!("shifted-native-{i}").into_bytes()));
        write_bank(shifted_dir.path(), &shifted_rows);

        // Simulate 3 deleted rows at canonical 10..13 so canonical 1678..=1682
        // map to native 1675..=1679.
        let shifted = PackedLanguage::load_with_offset_runs(
            &shifted_dir.path().join("tycoon"),
            1688,
            &[(0, 0, 10), (13, 10, 1675)],
        )
        .unwrap();
        let projected = shifted.rows();
        for (canonical, native) in [(1678, 1675), (1680, 1677), (1679, 1676), (1682, 1679)] {
            let expected = format!("shifted-native-{native}").into_bytes();
            assert_eq!(shifted.row(canonical).unwrap(), expected);
            assert_eq!(projected[canonical as usize], expected);
        }
        assert_eq!(shifted.row(10).unwrap(), neutral_label(&alphabet));
        assert_eq!(shifted.row(12).unwrap(), neutral_label(&alphabet));

        let identity_dir = tempfile::tempdir().unwrap();
        let mut identity_rows = vec![alphabet];
        identity_rows.extend((1..1688).map(|i| format!("identity-row-{i}").into_bytes()));
        write_bank(identity_dir.path(), &identity_rows);

        let identity = PackedLanguage::load(&identity_dir.path().join("tycoon")).unwrap();
        let identity_projected = identity.rows();
        for id in [1678, 1680, 1679, 1682] {
            let expected = format!("identity-row-{id}").into_bytes();
            assert_eq!(identity.row(id).unwrap(), expected);
            assert_eq!(identity_projected[id as usize], expected);
        }
    }

    #[test]
    fn absent_known_rows_use_engine_wording_without_notice_and_supplied_rows_win() {
        use crate::executable::notice::Report;

        let write_bank = |dir: &Path, rows: &[Vec<u8>]| {
            let off: Vec<u8> = rows
                .iter()
                .flat_map(|r| u16::try_from(r.len()).unwrap().to_le_bytes())
                .collect();
            fs::write(dir.join("tycoon.off"), off).unwrap();
            fs::write(dir.join("tycoon.bin"), rows.concat()).unwrap();
        };

        // Invented non-identity character map so encoding through row 0 is tested.
        let alphabet: Vec<u8> = (0u8..95).map(|i| i.wrapping_add(100)).collect();

        // 1) Invented bank lacking canonical ids 2226..=2240 (15 rows), all covered
        // by engine wording: both row() and rows() return encoded wording, no notice.
        let report = Report::default();
        let scope = report.enter();
        let lacking_dir = tempfile::tempdir().unwrap();
        let mut lacking_rows = vec![alphabet.clone()];
        lacking_rows.extend((1..2226).map(|i| format!("native-{i}").into_bytes()));
        lacking_rows.push(b"native-tail".to_vec());
        write_bank(lacking_dir.path(), &lacking_rows);

        let lacking = PackedLanguage::load_with_offset_runs(
            &lacking_dir.path().join("tycoon"),
            2242,
            &[(0, 0, 2226), (2241, 2226, 1)],
        )
        .unwrap();
        let projected = lacking.rows();
        for id in [2226, 2227, 2228, 2239, 2240] {
            let expected =
                encode_label(&alphabet, crate::engine_wording::label_for_row(id).unwrap());
            assert_eq!(lacking.row(id).unwrap(), expected);
            assert_eq!(projected[id as usize], expected);
        }
        assert_eq!(lacking.row(2241).unwrap(), b"native-tail");
        assert!(report.notices().is_empty(), "{:?}", report.notices());

        // An absent id outside the table still returns the neutral label and raises a notice.
        assert_eq!(lacking.row(9999).unwrap(), neutral_label(&alphabet));
        assert_eq!(report.notices().len(), 1);
        assert_eq!(report.notices()[0].feature, "Labels");
        drop(scope);

        // 2) A bank that supplies row 2239 keeps its own bytes unchanged.
        let present_dir = tempfile::tempdir().unwrap();
        let mut present_rows = vec![alphabet.clone()];
        present_rows.extend((1..=2240).map(|i| format!("player-row-{i}").into_bytes()));
        write_bank(present_dir.path(), &present_rows);

        let present = PackedLanguage::load(&present_dir.path().join("tycoon")).unwrap();
        let present_projected = present.rows();
        assert_eq!(present.row(2239).unwrap(), b"player-row-2239");
        assert_eq!(present_projected[2239], b"player-row-2239");

        // 3) Characters missing from a short alphabet fall back to '?' just like neutral_label.
        let mut short_map = vec![0u8; usize::from(b'?' - 32) + 1];
        short_map[usize::from(b'?' - 32)] = 77;
        short_map[usize::from(b' ' - 32)] = 5;
        let encoded = encode_label(&short_map, "A ?");
        assert_eq!(encoded, vec![77, 5, 77]);
    }
}
