//! Canonical text identities and their validated native bank rows.
//! Validated older layouts use piecewise offsets. Other banks retain native
//! ordering until a semantic decoder supplies a stronger relationship.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextKey(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeTextRow(pub u32);

/// The existing interface's logical key space, not a required input row count.
pub const UI_TEXT_KEYS: usize = 2449;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Binding {
    Missing,
    Legacy(NativeTextRow),
    Row(NativeTextRow),
    Ambiguous,
}

#[derive(Clone, Debug)]
pub struct TextNamespace {
    bank: Option<[u8; 32]>,
    rows: Vec<Binding>,
    native_rows: usize,
}

impl TextNamespace {
    /// Decoders bind only fields whose semantic role they have validated in
    /// the user's resources/registrations. Unbound keys remain unavailable.
    pub fn unresolved(keys: usize, off: &[u8], bin: &[u8]) -> Self {
        Self {
            bank: Some(bank_identity(off, bin)),
            rows: vec![Binding::Missing; keys],
            native_rows: off.len() / 2,
        }
    }

    pub fn bind(&mut self, key: TextKey, row: NativeTextRow) -> Result<(), String> {
        if self.bank.is_none() {
            return Err("source row bindings must precede canonical board projection".into());
        }
        if key.0 == 0 && row.0 != 0 {
            return Err("character-map key must refer to native row zero".into());
        }
        if row.0 as usize >= self.native_rows || row.0 > i32::MAX as u32 {
            return Err("text binding native row outside bank".into());
        }
        let binding = self
            .rows
            .get_mut(key.0 as usize)
            .ok_or("text binding canonical key outside namespace")?;
        *binding = match *binding {
            Binding::Missing | Binding::Legacy(_) => Binding::Row(row),
            Binding::Row(previous) if previous == row => Binding::Row(row),
            _ => Binding::Ambiguous,
        };
        Ok(())
    }

    pub fn native_row(&self, key: TextKey) -> Option<NativeTextRow> {
        match self.rows.get(key.0 as usize)? {
            Binding::Row(row) | Binding::Legacy(row) => Some(*row),
            _ => None,
        }
    }

    /// Inverse lookup for a schema-declared source text ID. Repeated bank
    /// payloads do not identify a key; conflicting/aliased roles are unavailable.
    pub fn canonical_key(&self, row: NativeTextRow) -> Option<TextKey> {
        let mut keys =
            (0..self.rows.len()).filter(|&i| self.native_row(TextKey(i as u32)) == Some(row));
        let key = keys.next()?;
        keys.next().is_none().then_some(TextKey(key as u32))
    }

    pub(crate) fn for_executable(bytes: &[u8]) -> Option<Self> {
        Self::from_runs(super::text_banks::executable_runs(bytes)?)
    }

    pub(crate) fn for_raw(raw: &super::raw_pe::RawPe<'_>) -> Option<Self> {
        Self::from_runs(super::text_banks::executable_runs_for_digest(
            &raw.sha256_hex(),
        )?)
    }

    fn from_runs(runs: &'static [super::text_banks::OffsetRun]) -> Option<Self> {
        let native_rows = runs.iter().map(|r| r.native + r.count).max()? as usize;
        let mut result = Self {
            bank: Some([0; 32]),
            rows: vec![Binding::Missing; UI_TEXT_KEYS],
            native_rows,
        };
        result.bind_offsets(runs).ok()?;
        Some(result)
    }

    pub fn key_count(&self) -> usize {
        self.rows.len()
    }

    pub(crate) fn native_row_count(&self) -> usize {
        self.native_rows
    }

    pub(crate) fn complete_or(&self, covered: impl Fn(u32) -> bool) -> bool {
        self.rows
            .iter()
            .enumerate()
            .all(|(id, r)| matches!(r, Binding::Row(_) | Binding::Legacy(_)) || covered(id as u32))
    }

    pub(crate) fn accepts(&self, off: &[u8], bin: &[u8]) -> bool {
        self.native_rows == off.len() / 2
            && self.bank.is_none_or(|bank| bank == bank_identity(off, bin))
    }

    pub(crate) fn identity(rows: usize) -> Self {
        Self {
            bank: None,
            rows: (0..rows)
                .map(|i| Binding::Row(NativeTextRow(i as u32)))
                .collect(),
            native_rows: rows,
        }
    }

    /// Board banks use their own local row space. The board overlay projects
    /// these rows into the main UI namespace; they are not partial UI banks.
    pub(crate) fn board_local(off: &[u8], bin: &[u8]) -> Self {
        let mut namespace = Self::identity(off.len() / 2);
        namespace.bank = Some(bank_identity(off, bin));
        namespace
    }

    fn bind_offsets(&mut self, runs: &[super::text_banks::OffsetRun]) -> Result<(), String> {
        for run in runs {
            for i in 0..run.count {
                let key = run
                    .canonical
                    .checked_add(i)
                    .ok_or("canonical text offset overflow")?;
                let row = run
                    .native
                    .checked_add(i)
                    .ok_or("native text offset overflow")?;
                self.bind(TextKey(key), NativeTextRow(row))?;
            }
        }
        Ok(())
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn from_offset_runs(
        keys: usize,
        off: &[u8],
        bin: &[u8],
        runs: &[(u32, u32, u32)],
    ) -> Result<Self, String> {
        let offset_runs: Vec<_> = runs
            .iter()
            .map(|&(canonical, native, count)| super::text_banks::OffsetRun {
                canonical,
                native,
                count,
            })
            .collect();
        let mut result = Self::unresolved(keys, off, bin);
        result.bind_offsets(&offset_runs)?;
        Ok(result)
    }

    pub(crate) fn for_bank(off: &[u8], bin: &[u8], rows: usize) -> Self {
        if let Some(runs) = super::text_banks::offset_runs(off, bin) {
            let mut result = Self::unresolved(UI_TEXT_KEYS, off, bin);
            if result.bind_offsets(runs).is_ok() {
                return result;
            }
        }
        // Row zero is always the format's character map. Neither row
        // shapes nor format directives uniquely identify the other roles:
        // preserve the existing supplied order instead of suppressing UI.
        // A validated structural binding can replace this weaker fallback.
        if rows != UI_TEXT_KEYS {
            crate::content_notice::once(
                crate::content_notice::Feature::Labels,
                "This language bank has an unrecognized layout; retaining its supplied row ordering.",
            );
        }
        Self {
            bank: Some(bank_identity(off, bin)),
            rows: (0..rows)
                .map(|i| Binding::Legacy(NativeTextRow(i as u32)))
                .collect(),
            native_rows: rows,
        }
    }
}

// Private runtime identity, never persisted or printed as a content signature.
fn bank_identity(off: &[u8], bin: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update((off.len() as u64).to_le_bytes());
    hash.update(off);
    hash.update(bin);
    hash.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::executable::text_banks::OffsetRun;

    #[test]
    fn piecewise_offsets_leave_only_declared_gaps_unavailable() {
        let mut namespace = TextNamespace::unresolved(6, &[0; 8], &[]);
        namespace
            .bind_offsets(&[
                OffsetRun {
                    canonical: 0,
                    native: 0,
                    count: 2,
                },
                OffsetRun {
                    canonical: 4,
                    native: 2,
                    count: 2,
                },
            ])
            .unwrap();
        for (key, expected) in [Some(0), Some(1), None, None, Some(2), Some(3)]
            .into_iter()
            .enumerate()
        {
            assert_eq!(
                namespace.native_row(TextKey(key as u32)),
                expected.map(NativeTextRow)
            );
        }
        assert!(
            namespace
                .bind_offsets(&[OffsetRun {
                    canonical: 5,
                    native: 3,
                    count: 2
                }])
                .is_err()
        );
        assert!(
            namespace
                .bind_offsets(&[OffsetRun {
                    canonical: 1,
                    native: u32::MAX,
                    count: 2
                }])
                .is_err()
        );
    }

    /// An invented bank with `rows` rows whose first row has `map_length` bytes
    /// and whose row `i` reads "row-i".
    fn invented_bank(rows: usize, map_length: usize) -> (Vec<u8>, Vec<u8>) {
        let mut bank = vec![vec![b'm'; map_length]];
        bank.extend((1..rows).map(|i| format!("row-{i}").into_bytes()));
        let off = bank
            .iter()
            .flat_map(|r| (r.len() as u16).to_le_bytes())
            .collect();
        (off, bank.concat())
    }

    fn native_rows(namespace: &TextNamespace) -> Vec<Option<u32>> {
        (0..namespace.key_count() as u32)
            .map(|key| namespace.native_row(TextKey(key)).map(|row| row.0))
            .collect()
    }

    #[test]
    fn a_bank_shaped_like_1_2_is_read_with_the_1_2_shift_in_any_language() {
        use crate::executable::notice::Report;
        let report = Report::default();
        let _scope = report.enter();
        let (off, bin) = invented_bank(2440, 224);
        let namespace = TextNamespace::for_bank(&off, &bin, 2440);
        let rows = native_rows(&namespace);
        assert_eq!(rows.len(), UI_TEXT_KEYS);
        let expected = |key: usize| match key {
            0..2226 => Some(key as u32),
            2226..2231 => Some(key as u32 + 1),
            // Nothing of the bank stands in for the ten engine-worded rows.
            2231..2241 => None,
            _ => Some(key as u32 - 9),
        };
        for (key, row) in rows.iter().enumerate() {
            assert_eq!(*row, expected(key), "key {key}");
        }
        assert!(report.notices().is_empty(), "{:?}", report.notices());
    }

    #[test]
    fn banks_not_shaped_like_1_2_keep_their_supplied_order_and_say_so() {
        use crate::executable::notice::Report;
        // One row short, one row long, and a 1.2-sized bank without a
        // 224-byte character map: none is the 1.2 layout.
        for (rows, map_length) in [(2439, 224), (2441, 224), (2440, 223)] {
            let report = Report::default();
            let _scope = report.enter();
            let (off, bin) = invented_bank(rows, map_length);
            let namespace = TextNamespace::for_bank(&off, &bin, rows);
            assert_eq!(namespace.key_count(), rows);
            for key in 0..rows {
                assert_eq!(
                    namespace.native_row(TextKey(key as u32)).unwrap().0,
                    key as u32
                );
            }
            assert_eq!(report.notices().len(), 1, "{rows} rows, map {map_length}");
            assert_eq!(report.notices()[0].feature, "Labels");
        }
    }

    #[test]
    fn a_bank_with_the_1_3_row_count_stays_positional_without_a_notice() {
        use crate::executable::notice::Report;
        let report = Report::default();
        let _scope = report.enter();
        let (off, bin) = invented_bank(UI_TEXT_KEYS, 224);
        let namespace = TextNamespace::for_bank(&off, &bin, UI_TEXT_KEYS);
        assert!(
            native_rows(&namespace)
                .iter()
                .enumerate()
                .all(|(key, row)| *row == Some(key as u32))
        );
        assert!(report.notices().is_empty(), "{:?}", report.notices());
    }
}
