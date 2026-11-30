//! Transitional named accessors. No native source positions reach consumers.
use super::PeImage;
use crate::game_data::{Absence, GameItem, ItemKey, players};
impl PeImage<'_> {
    /// A named product whose consumer cannot run without it.
    pub fn item<T: GameItem>(&self, key: ItemKey<T>) -> Result<&T, String> {
        self.game_data()?.get(key).map_err(|e| e.to_string())
    }
    fn optional_player_item<T: GameItem>(&self, key: ItemKey<T>) -> Result<Option<&T>, String> {
        match self.game_data()?.get(key) {
            Ok(value) => Ok(Some(value)),
            Err(error)
                if matches!(
                    error.reason,
                    Absence::Uncatalogued | Absence::UnsupportedSchema
                ) =>
            {
                Err(error.to_string())
            }
            Err(_) => Ok(None), // The retained report already names the unavailable feature.
        }
    }
    pub fn initial_player_cash(&self) -> Result<f32, String> {
        self.game_data()?
            .get(players::INITIAL_CASH)
            .map(|v| v.amount)
            .map_err(|e| e.to_string())
    }
    pub fn default_player_name(&self) -> Result<Option<&[u8]>, String> {
        Ok(self
            .optional_player_item(players::DEFAULT_NAME)?
            .map(|v| v.bytes.as_slice()))
    }
    pub fn player_notification_threshold(&self) -> Result<Option<f32>, String> {
        Ok(self
            .optional_player_item(players::NOTIFICATION)?
            .map(|v| v.threshold))
    }
    pub fn player_appearance(&self) -> Result<Option<[i32; 6]>, String> {
        Ok(self
            .optional_player_item(players::APPEARANCE)?
            .map(|v| v.selectors))
    }
    pub fn session_save_compatibility(&self) -> Result<[u8; 40], String> {
        self.game_data()?
            .get(players::SAVE_COMPATIBILITY)
            .map(|v| v.encode())
            .map_err(|e| e.to_string())
    }
}
