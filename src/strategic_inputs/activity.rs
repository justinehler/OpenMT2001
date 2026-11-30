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
}
impl Activity {
    pub fn tick(&mut self, blocked: bool, sample: impl FnOnce(Page) -> Result<Sample, String>) {
        if self.admitted && !blocked {
            self.update = Some(sample(self.page));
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
