//! Shared world identities used across the simulation.
use super::{GameItem, ItemKey};
pub use crate::executable::world::CategoryCatalog;
impl GameItem for CategoryCatalog {}
pub const CATEGORY_CATALOG: ItemKey<CategoryCatalog> = ItemKey::new("world", "category_catalog", 1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupMembership {
    pub categories: [[i32; 4]; 12],
}
impl GameItem for GroupMembership {}
pub const GROUP_MEMBERSHIP: ItemKey<GroupMembership> = ItemKey::new("world", "group_membership", 1);
