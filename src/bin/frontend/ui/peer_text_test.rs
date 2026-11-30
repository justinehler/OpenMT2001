//! Synthetic alphabets and peer frames shared by frontend tests.
pub use openmt2001::network::peer_text_test::{cases, received_chat, received_snapshot, snapshot};

pub fn alphabet() -> Vec<u8> {
    let mut row: Vec<u8> = (0..224).collect();
    row[0xe9 - 32] = 7;
    row[0xff - 32] = 255; // An existing map entry can still lack a font glyph.
    row
}
