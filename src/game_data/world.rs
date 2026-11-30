//! Shared world identities used across the simulation.
use super::{GameItem, ItemKey};
pub use crate::executable::world::CategoryCatalog;
impl GameItem for CategoryCatalog {}
pub const CATEGORY_CATALOG: ItemKey<CategoryCatalog> = ItemKey::new("world", "category_catalog", 1);
