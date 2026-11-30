//! Worker-side by-value producer, called before camera Worker::request.
//! Host receives these values without an event-thread Session lookup.
use super::selection::SelectedBuilding;

pub fn selected_business(
    session: &crate::fresh_city::Session<'_>,
    target: u32,
) -> Result<SelectedBuilding, String> {
    openmt2001::camera::script_api::selected_business(
        &session.world.ledgers.businesses,
        &session.world.buildings,
        &session.world.categories,
        target,
    )
}
