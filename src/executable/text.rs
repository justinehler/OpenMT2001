//! Canonical text identities and their validated native bank rows.
//! A row count, row length, repeated label or global offset is not an identity.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextKey(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeTextRow(pub u32);

/// The existing interface's logical key space, not a required input row count.
pub const UI_TEXT_KEYS: usize = 2449;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Binding {
    Missing,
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
            Binding::Missing => Binding::Row(row),
            Binding::Row(previous) if previous == row => Binding::Row(row),
            _ => Binding::Ambiguous,
        };
        Ok(())
    }

    pub fn native_row(&self, key: TextKey) -> Option<NativeTextRow> {
        match self.rows.get(key.0 as usize)? {
            Binding::Row(row) => Some(*row),
            _ => None,
        }
    }

    pub fn key_count(&self) -> usize {
        self.rows.len()
    }

    pub(crate) fn complete(&self) -> bool {
        self.rows.iter().all(|r| matches!(r, Binding::Row(_)))
    }

    pub(crate) fn has_labels(&self) -> bool {
        self.rows
            .iter()
            .skip(1)
            .any(|r| matches!(r, Binding::Row(_)))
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

    pub(crate) fn for_bank(off: &[u8], bin: &[u8], rows: usize) -> Self {
        if super::text_banks::has_canonical_order(off, bin) {
            let mut result = Self::identity(rows);
            result.bank = Some(bank_identity(off, bin));
            result
        } else {
            let mut result = Self::unresolved(UI_TEXT_KEYS, off, bin);
            // Row zero is the format's character map, not a positional label.
            result.rows[0] = Binding::Row(NativeTextRow(0));
            result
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
