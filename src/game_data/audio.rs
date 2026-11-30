//! Checked resource bindings from the player's executable.
use super::{GameItem, ItemKey};

#[derive(Clone, Copy, Debug)]
pub enum AuctionVoice {
    Bid,
    Win,
    Withdraw,
}
impl AuctionVoice {
    pub fn index(self) -> usize {
        match self {
            Self::Bid => 0,
            Self::Win => 1,
            Self::Withdraw => 2,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuctionVoices {
    pub rows: [[String; 3]; 10],
}
impl GameItem for AuctionVoices {}
pub const AUCTION_VOICES: ItemKey<AuctionVoices> = ItemKey::new("audio", "auction_voices", 1);
