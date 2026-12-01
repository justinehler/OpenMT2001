//! Finite modern presentation subscription for original C activity.
use super::{Inputs, Tables};
use std::sync::Arc;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Other,
    People,
    Prestige,
    Ownership,
    Finance,
    Owned,
}

#[derive(Default)]
pub struct Activity {
    pub admitted: bool,
    pub page: Page,
    pub update: Option<Result<Sample, String>>,
    pub world: World,
}

/// Finite C cache and D clock shared by the worker timers and presentation.
/// Property IDs here are independent of the committed world selection.
#[derive(Default)]
pub struct World {
    pub visible: bool,
    pub pointer: WorldPointer,
    pub category: Option<usize>,
    pub messages: u32,
}

#[derive(Clone, Copy, Default)]
pub struct WorldPointer {
    pub strategic: bool,
    pub occupied: bool,
    pub inside_report: bool,
    pub property: Option<usize>,
    pub list_category: Option<usize>,
    pub clear_list_cache: bool,
}

impl World {
    /// 0x4c2e7d: UI occupancy returns before the footer; a strategic miss
    /// clears only outside C's current open/moving/closed parent rectangle.
    pub fn controller(&mut self, admitted: bool) {
        if !admitted || self.pointer.occupied {
            return;
        }
        if let Some(category) = self.pointer.property {
            self.category = Some(category);
        } else if self.pointer.strategic && !self.pointer.inside_report {
            self.category = None;
        }
    }

    /// 0x41193a and 0x4117b0 run on C messages, including activity.
    pub fn report_message(&mut self) {
        if self.pointer.inside_report {
            self.category = None;
            if !self.pointer.clear_list_cache {
                self.category = self.pointer.list_category;
            }
        }
    }

    /// 0x42bff0 increments once for each admitted message, even paused.
    pub fn message(&mut self, count: u32) {
        if self.visible {
            self.messages = self.messages.wrapping_add(count);
        }
    }
}

impl Activity {
    pub fn tick(&mut self, blocked: bool, sample: impl FnOnce(Page) -> Result<Sample, String>) {
        if !blocked {
            self.world.message(1);
        }
        if self.admitted && !blocked {
            self.update = Some(sample(self.page));
            self.world.report_message();
        }
    }
}

pub struct Sample {
    pub input: Arc<Inputs>,
    pub people: Option<crate::city_people::Report>,
    pub page: Page,
}
impl Sample {
    pub fn capture(
        session: &crate::session::Session<'_>,
        assets: &crate::session::CommandAssets<'_, '_>,
        page: Page,
    ) -> Result<Self, String> {
        let input = Arc::new(Inputs::capture(
            session,
            Arc::new(Tables::capture(assets.image)?),
        )?);
        // 0x411140 rebuilds only the visible page, after restoring owner colors
        // and refreshing the retained poll. Do not rebuild the whole scene.
        let people_needed =
            page == Page::People || (page == Page::Finance && input.scan_enable == 0);
        Ok(Self {
            people: people_needed
                .then(|| {
                    crate::city_people::Report::from_world(
                        &session.world,
                        assets.image,
                        &session.roster.manager,
                    )
                })
                .transpose()?,
            input,
            page,
        })
    }
}

#[cfg(test)]
mod presentation_tests {
    use super::*;

    #[test]
    fn strategic_cache_follows_hover_without_changing_the_list_selection() {
        let mut world = World {
            pointer: WorldPointer {
                strategic: true,
                property: Some(7),
                list_category: Some(2),
                ..Default::default()
            },
            ..Default::default()
        };
        world.controller(false);
        assert_eq!(world.category, None);
        world.controller(true);
        assert_eq!(world.category, Some(7));
        assert_eq!(world.pointer.list_category, Some(2));
        world.pointer.property = None;
        world.pointer.inside_report = true;
        world.controller(true);
        assert_eq!(world.category, Some(7));
        world.report_message();
        assert_eq!(world.category, Some(2));
        world.pointer.occupied = true;
        world.pointer.inside_report = false;
        world.controller(true);
        assert_eq!(world.category, Some(2), "UI return precedes cache footer");
        world.pointer.occupied = false;
        world.pointer.strategic = false;
        world.controller(true);
        assert_eq!(
            world.category,
            Some(2),
            "a nonstrategic miss retains the cache"
        );
        world.pointer.strategic = true;
        world.controller(true);
        assert_eq!(world.category, None, "empty strategic map retires cache");
    }

    #[test]
    fn report_refresh_replaces_or_clears_only_the_cache_under_the_pointer() {
        let mut world = World {
            category: Some(7),
            ..Default::default()
        };
        world.report_message();
        assert_eq!(world.category, Some(7));
        world.pointer.inside_report = true;
        world.pointer.list_category = Some(4);
        world.report_message();
        assert_eq!(world.category, Some(4));
        world.pointer.list_category = None;
        world.report_message();
        assert_eq!(world.category, None, "rebuilt list has no selected row");
        world.pointer.list_category = Some(4);
        world.pointer.clear_list_cache = true;
        world.report_message();
        assert_eq!(
            world.category, None,
            "poll page clears without selecting a property"
        );
    }

    #[test]
    fn d_activity_is_independent_of_the_collapsed_c_report_and_media_gated() {
        let mut activity = Activity::default();
        activity.world.visible = true;
        activity.tick(false, |_| panic!("closed C must not sample world"));
        assert_eq!(activity.world.messages, 1);
        activity.tick(true, |_| panic!("media gate must not sample world"));
        assert_eq!(activity.world.messages, 1);
        activity.world.visible = false;
        activity.tick(false, |_| panic!("hidden C must not sample world"));
        assert_eq!(activity.world.messages, 1);
    }
}
