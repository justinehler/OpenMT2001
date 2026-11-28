//! Multiplayer map download. A joining player whose copy of the selected map
//! is missing asks the authority for it (kind 13, 0x4509c0); the authority
//! reads its `MAPS/Multiplayer/<name>` and sends it in 2048-byte pieces
//! (kind 14, 0x450870); the player writes each piece as it arrives and installs
//! the map only on the final one (0x450a30). Files are handled by
//! `skirmish_maps`; this module is the wire shape and the authority's reader.
use super::{Error, Result};

/// Bytes of map data per piece (0x450870 reads at most 0x800 per loop).
pub const CHUNK: usize = 2048;
/// The original name field is 256 bytes including its NUL.
pub const MAX_NAME: usize = 255;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chunk {
    /// The requested map name, repeated in every piece.
    pub name: Vec<u8>,
    /// Exactly the bytes this piece carries, at most `CHUNK`.
    pub data: Vec<u8>,
    /// Set on the piece that ends the file; only it completes the download.
    pub last: bool,
}
impl Chunk {
    pub(super) fn validate(&self) -> Result<()> {
        validate_name(&self.name)?;
        if self.data.len() > CHUNK {
            return Err(Error::Oversized);
        }
        Ok(())
    }
}
pub(super) fn validate_name(name: &[u8]) -> Result<()> {
    if name.is_empty() || name.len() > MAX_NAME || name.contains(&0) {
        return Err(Error::Content);
    }
    Ok(())
}

/// The original's map checksum: the sum of every byte (0x48d850, 0x48d8e0).
pub fn checksum(bytes: &[u8]) -> u32 {
    bytes
        .iter()
        .fold(0u32, |sum, &b| sum.wrapping_add(u32::from(b)))
}

/// The authority's send loop over one file. Each piece reads up to 2048
/// bytes and is final when it read fewer, so the loop ends on end of file
/// rather than on any acknowledgement. A file whose length is a multiple of
/// 2048 (including an empty one) therefore ends with a final empty piece.
#[derive(Clone, Debug)]
pub struct Source {
    name: Vec<u8>,
    bytes: Vec<u8>,
    next: usize,
}
impl Source {
    pub fn new(name: Vec<u8>, bytes: Vec<u8>) -> Result<Self> {
        validate_name(&name)?;
        Ok(Self {
            name,
            bytes,
            next: 0,
        })
    }
    /// Number of pieces the whole file takes.
    pub fn pieces(&self) -> usize {
        self.bytes.len() / CHUNK + 1
    }
    /// The next piece without consuming it, so a full send queue can retry it.
    pub fn peek(&self) -> Option<Chunk> {
        if self.next >= self.pieces() {
            return None;
        }
        let start = self.next * CHUNK;
        let data = self.bytes[start..self.bytes.len().min(start + CHUNK)].to_vec();
        Some(Chunk {
            name: self.name.clone(),
            last: data.len() < CHUNK,
            data,
        })
    }
    pub fn advance(&mut self) {
        self.next += 1;
    }
    pub fn finished(&self) -> bool {
        self.next >= self.pieces()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces(length: usize) -> Vec<Chunk> {
        let bytes: Vec<u8> = (0..length).map(|i| (i % 251) as u8).collect();
        let mut source = Source::new(b"test.lua".to_vec(), bytes.clone()).unwrap();
        let mut out = vec![];
        while let Some(chunk) = source.peek() {
            source.advance();
            out.push(chunk);
        }
        assert!(source.finished());
        let joined: Vec<u8> = out.iter().flat_map(|c| c.data.clone()).collect();
        assert_eq!(joined, bytes);
        assert_eq!(out.iter().filter(|c| c.last).count(), 1);
        assert!(out.last().unwrap().last);
        out
    }

    #[test]
    fn final_piece_is_the_first_short_read() {
        let lengths = |length| {
            pieces(length)
                .iter()
                .map(|c| c.data.len())
                .collect::<Vec<_>>()
        };
        assert_eq!(lengths(0), [0]);
        assert_eq!(lengths(10), [10]);
        // Exact multiples of 2048 end with a final zero-byte piece.
        assert_eq!(lengths(CHUNK), [CHUNK, 0]);
        assert_eq!(lengths(2 * CHUNK), [CHUNK, CHUNK, 0]);
        assert_eq!(lengths(2 * CHUNK + 1), [CHUNK, CHUNK, 1]);
    }

    #[test]
    fn checksum_sums_bytes() {
        assert_eq!(checksum(&[]), 0);
        assert_eq!(checksum(&[255, 255, 1]), 511);
    }
}
