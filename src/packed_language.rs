//! Packed language tables (an `.off` file of u16 row lengths and a `.bin` file
//! of row bytes), as the original's text resources (native 4c1380) hold them.
//! The `test_*` functions are fixtures for the binary's tests.
use std::{fs, ops::Range, path::Path};

/// All row references are IDs re-resolved through this one current allocation.
/// Neither a copied alphabet nor cached row slices survive a board replacement.
#[derive(Clone, Debug)]
pub struct PackedLanguage {
    bytes: Vec<u8>,
    ranges: Vec<Range<usize>>,
    neutral: Vec<u8>,
}
impl PackedLanguage {
    /// Factored existing menu/tooltip/result parser: OFF contains u16 lengths.
    pub fn parse(off: &[u8], bytes: Vec<u8>) -> Result<Self, String> {
        if !off.len().is_multiple_of(2) {
            return Err("packed language: incomplete OFF length".into());
        }
        let mut at = 0usize;
        let mut ranges = Vec::new();
        for n in off.chunks_exact(2) {
            let end = at
                .checked_add(usize::from(u16::from_le_bytes(n.try_into().unwrap())))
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
        let neutral = neutral_label(&bytes[ranges[0].clone()]);
        Ok(Self {
            bytes,
            ranges,
            neutral,
        })
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        let read = |extension| {
            let p = path.with_extension(extension);
            fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))
        };
        Self::parse(&read("off")?, read("bin")?).map_err(|e| format!("{}: {e}", path.display()))
    }
    pub fn row(&self, id: u32) -> Result<&[u8], String> {
        // Native identifiers are signed integers. Negative/sentinel bit
        // patterns are malformed metadata, not absent optional labels.
        if id > i32::MAX as u32 {
            return Err(format!("actual language identifier{id} is negative"));
        }
        match self.ranges.get(id as usize) {
            Some(range) => Ok(&self.bytes[range.clone()]),
            None => {
                crate::content_notice::once(
                    crate::content_notice::Feature::Labels,
                    "A label is absent from the supplied language bank; using a neutral label.",
                );
                Ok(&self.neutral)
            }
        }
    }

    pub fn row_range(&self, id: u32) -> Result<Range<usize>, String> {
        self.ranges
            .get(id as usize)
            .cloned()
            .ok_or_else(|| format!("language range{id} absent"))
    }
    pub fn rows(&self) -> Vec<&[u8]> {
        self.ranges.iter().map(|r| &self.bytes[r.clone()]).collect()
    }
    pub fn row_count(&self) -> usize {
        self.ranges.len()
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
        *self = Self::parse(&off, rows.concat())?;
        Ok(())
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn test_rows(rows: Vec<Vec<u8>>) -> Self {
        let off = rows
            .iter()
            .flat_map(|r| u16::try_from(r.len()).unwrap().to_le_bytes())
            .collect::<Vec<_>>();
        Self::parse(&off, rows.concat()).unwrap()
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
            .ranges
            .get(i - start + 1)
            .map(|r| board.bytes[r.clone()].to_vec())
            .unwrap_or_else(|| neutral.clone());
    }
    Ok(())
}
/// Encode our own label through the user's character map, never assuming ASCII
/// bytes are glyph indices. An incomplete alphabet falls back to its '?' glyph.
fn neutral_label(map: &[u8]) -> Vec<u8> {
    let fallback = map.get(usize::from(b'?' - 32)).copied().unwrap_or(0);
    b"Unavailable"
        .iter()
        .map(|b| map.get(usize::from(*b - 32)).copied().unwrap_or(fallback))
        .collect()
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
}
