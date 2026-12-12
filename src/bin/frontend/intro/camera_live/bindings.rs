//! Exact root callback bindings and guarded transfer/installation helper.
//! Intro owns channel/lifetime/save composition; this file starts no worker.
use super::{
    super::{Assets, Inspection},
    context::UiJoins,
    navigation,
    owner::Owner,
};
pub type Tutorial = fn(
    &mut Inspection,
    &mut Assets,
    crate::live_host::camera_bridge::NativeOperation,
    &mut Owner,
) -> Result<(), String>;
///No successful missing family: navigation::primary_clear first performs the
///actual branch preflight. Tutorial callback remains explicitly supplied.
pub fn joins(tutorial: Option<Tutorial>) -> UiJoins {
    UiJoins {
        primary_clear: Some(navigation::primary_clear),
        navigation: Some(navigation::apply),
        tutorial,
    }
}
