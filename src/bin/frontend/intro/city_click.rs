//! 4433d5..4433f7: light-click admission is held entry, independent of actions.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Target {
    Business(usize, usize),
    Property(usize, usize),
    Locator(crate::locator::Action),
    Adjustment(usize, crate::business_adjustment::ClickTarget),
    Card(usize),
    Comparison(usize),
    Chat(usize),
    Announcement,
    Prompt(usize),
    Quit(usize),
    MarketShare,
    MainToggle,
}

#[derive(Default)]
pub(super) struct Input {
    pub(super) held: bool,
    entry: Option<Target>,
}
impl Input {
    pub(super) fn sample(
        &mut self,
        target: Option<Target>,
    ) -> Option<crate::gameplay_sound::Operation> {
        if !self.held {
            self.entry = None;
            return None;
        }
        // 0x443350/0x43c8e0 retain the first admitted visual child. A
        // physical leave or another button does not deliver a new entry.
        if self.entry.is_some() {
            return None;
        }
        self.entry = Some(target?);
        Some(crate::gameplay_sound::Operation::UiLightClick)
    }
}

fn button_at(point: Option<[f32; 2]>, bounds: &[[f32; 4]]) -> Option<usize> {
    let [x, y] = point?;
    bounds
        .iter()
        .position(|&[l, t, r, b]| x >= l && x <= r && y >= t && y <= b)
}

impl Intro {
    pub(super) fn sample_city_click(&mut self, down: Option<bool>) {
        let (Some(view), Some(menu)) = (&mut self.inspection, &self.menu) else {
            return;
        };
        if let Some(down) = down {
            view.city_click.held = down;
        }
        if !view.interface_input_enabled() {
            let _ = view.city_click.sample(None);
            return;
        }
        let target =
            view.city_click_target(menu, &self.assets.selection.blocks, &self.assets.time_panel);
        if let Some(operation) = view.city_click.sample(target)
            && let Err(error) = view.gameplay_sound_player.apply(operation)
        {
            eprintln!("City button press sound: {error}");
        }
    }
}

impl Inspection {
    fn city_click_target(
        &mut self,
        menu: &crate::menu::Menu,
        blocks: &[openmt2001::board::Block],
        time: &crate::time_panel::Assets,
    ) -> Option<Target> {
        let point = self.pointer.map(|p| p.map(|v| v as f32 * 0.5));
        if self.result.is_some()
            || self.result_pending.is_some()
            || self.city_layers().statistics
            || self
                .live_status
                .as_ref()
                .is_some_and(|s| s.result_request.is_some() || s.result_review.is_some())
        {
            return None;
        }
        if self
            .live_status
            .as_ref()
            .is_some_and(|s| s.market_share.is_some())
            && !self.prompts.blocks_controls()
        {
            return point
                .filter(|p| menu.market_share_assets().button_at(*p))
                .map(|_| Target::MarketShare);
        }
        if self.game_options.quit_prompt.request().is_some() {
            return button_at(
                point,
                &menu.frontend_prompt_assets().frontend_dialog_buttons(2),
            )
            .map(Target::Quit);
        }
        // These widgets already request their own cue through the same player.
        if self.options_visible() || self.save_visible() || self.settings_visible() {
            return None;
        }
        if self.chat_panel.open {
            return self
                .live_status
                .as_ref()
                .and_then(|s| s.chat.as_ref())
                .and_then(|chat| {
                    self.chat_panel.click_target(
                        self.pointer,
                        menu.comparison_assets().chat_layout(),
                        chat,
                    )
                })
                .map(Target::Chat);
        }
        let offset = self
            .live_status
            .as_ref()
            .map_or([0.; 2], |s| s.tutorial_interaction.prompt_offset());
        let prompt_occupied = self.prompts.visible()
            && (self.prompts.input_captured()
                || point.is_some_and(|p| menu.prompt_assets().input_occupied(p, offset)));
        if prompt_occupied {
            let request = self.prompts.request()?;
            let bounds = if let Some(dialog) = request.dialog {
                menu.prompt_assets()
                    .dialog_buttons(dialog.button_count)
                    .into_iter()
                    .map(|b| {
                        [
                            b[0] + offset[0],
                            b[1] + offset[1],
                            b[2] + offset[0],
                            b[3] + offset[1],
                        ]
                    })
                    .collect::<Vec<_>>()
            } else {
                vec![menu.prompt_assets().button_at(offset)]
            };
            return button_at(point, &bounds).map(Target::Prompt);
        }
        let blocked = self.prompts.blocks_controls()
            || self
                .live_status
                .as_ref()
                .is_some_and(|s| s.tutorial_controls.all_disabled);
        let allowed = |id: Option<u32>| {
            !blocked
                || id.is_some_and(|id| {
                    self.live_status
                        .as_ref()
                        .is_some_and(|s| s.tutorial_enabled_controls.contains(&id))
                })
        };
        if !blocked && let Some(status) = &self.live_status {
            let entry_hit = button_at(point, &[menu.card_assets().entry]).is_some();
            if status.card.is_some() && menu.card_assets().contains(point)
                || entry_hit
                || self.card_input.captured()
            {
                return crate::card_panel::Input::click_target(
                    menu.card_assets(),
                    status.card,
                    status.card_entry,
                    point,
                )
                .map(Target::Card);
            }
            if status.time_display.visible && point.is_some_and(|p| time.contains(p)) {
                return None;
            }
        }
        if self.auction_visible() || self.planning.is_some() || self.planning_pending.is_some() {
            return None;
        }
        if !blocked
            && self
                .auction_notice
                .click_target(menu.auction_notice_assets(), point)
        {
            return Some(Target::Announcement);
        }
        // Fixed ordinary-property side buttons already have held-entry audio.
        if self
            .toolbar_policy(menu, blocks, true)
            .is_some_and(|q| point.is_some_and(|p| q.occupied(self.toolbar_bounds, p)))
        {
            return None;
        }
        if !self.strategic
            && self.main_panel_visible()
            && self.details_visible
            && self.adjustment.is_none()
            && self.operations.building.is_some()
            && point.is_some_and(|p| menu.business_assets().contains(p))
        {
            let Some(id) = self.operations.click_target(menu.business_assets(), point) else {
                return (allowed(None) && self.over_details()).then_some(Target::MainToggle);
            };
            let tutorial = self
                .operations
                .tutorial_control_at(menu.business_assets(), point);
            return allowed(tutorial).then_some(Target::Business(self.operations.building?, id));
        }
        if let Some(adjustment) = &mut self.adjustment {
            adjustment.pointer(menu.adjustment_assets(), self.pointer);
            let tutorial = adjustment.tutorial_control_at(menu.adjustment_assets(), self.pointer);
            return adjustment
                .click_target()
                .filter(|_| allowed(tutorial))
                .map(|id| Target::Adjustment(adjustment.building, id));
        }
        if self.statistics_visible() {
            let city_view = self.city_view();
            if let Some(comparison) = &mut self.comparison {
                comparison.set_city_view(city_view);
                if self.pointer.is_some_and(|p| comparison.contains(p)) {
                    let id = comparison.click_target(menu.comparison_assets(), self.pointer)?;
                    // 76..78 register toggle and metric arrows; portraits have no tutorial ID.
                    return allowed([76, 77, 78].get(id).copied())
                        .then_some(Target::Comparison(id));
                }
            }
        }
        let locator_occupied = self.strategic
            && self.locator.as_ref().is_some_and(|l| {
                self.pointer
                    .is_some_and(|p| menu.locator_assets().contains(l, p))
            });
        if self
            .live_status
            .as_ref()
            .is_some_and(|s| s.event_list_visible && self.auction.scene.is_none())
            && point.is_some_and(|p| menu.event_list_assets().contains(p))
            && !locator_occupied
        {
            return None;
        }
        if locator_occupied
            && !self.toolbar_right_held
            && (self.ui_graph.is_none() || self.graph_input(camera_live::ui_graph::PanelId::C))
            && let Some(locator) = &self.locator
        {
            return locator
                .click_target(menu.locator_assets(), self.pointer)
                .filter(|_| {
                    allowed(locator.tutorial_control_at(menu.locator_assets(), self.pointer))
                })
                .map(Target::Locator);
        }
        if !self.strategic
            && self.main_panel_visible()
            && self.details_visible
            && let Some(category) = self.utility_category(blocks)
            && let Some(report) = &self.block_information
        {
            let ordinary = self.ordinary_toolbar_category(blocks).is_some();
            if ordinary {
                menu.locator_assets().ordinary_body_pointer(
                    &mut self.utility_report,
                    self.pointer,
                    report,
                    category,
                );
            } else {
                menu.locator_assets().land_rent_pointer(
                    &mut self.utility_report,
                    self.pointer,
                    report,
                    category,
                );
            }
            let tutorial = if ordinary {
                menu.locator_assets().ordinary_body_tutorial_at(
                    &self.utility_report,
                    self.pointer,
                    report,
                    category,
                )
            } else {
                menu.locator_assets().property_tutorial_control_at(
                    &self.utility_report,
                    self.pointer,
                    report,
                    category,
                )
            };
            if let Some(id) = self.utility_report.click_target() {
                let rights_enabled = id != 102
                    || self.live_status.as_ref().is_none_or(|s| {
                        !s.tutorial_session || s.tutorial_enabled_controls.contains(&91)
                    });
                return (rights_enabled && allowed(tutorial))
                    .then_some(Target::Property(category, id));
            }
        }
        (allowed(None) && self.over_details()).then_some(Target::MainToggle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn city_press_click_each_group_requests_existing_cue_only_on_held_entry() {
        use crate::business_adjustment::ClickTarget;
        use crate::locator::Action;
        let mut targets = vec![
            Target::Announcement,
            Target::MarketShare,
            Target::MainToggle,
        ];
        targets.extend(
            (0..=8)
                .chain([100, 101, 200, 201])
                .map(|id| Target::Business(7, id)),
        );
        targets.extend(
            [
                9, 10, 11, 15, 16, 17, 18, 19, 33, 34, 35, 100, 101, 102, 1007,
            ]
            .map(|id| Target::Property(3, id)),
        );
        targets.extend(
            [
                Action::Toggle,
                Action::City,
                Action::Poll,
                Action::Player,
                Action::PeopleStep(false),
                Action::PeopleStep(true),
                Action::PeriodStep(false),
                Action::PeriodStep(true),
                Action::OwnershipBlock(3),
                Action::OwnedBusiness(7),
                Action::Scroll(-1),
                Action::Scroll(1),
            ]
            .map(Target::Locator),
        );
        targets.extend((0..4).map(|id| Target::Locator(Action::CityMode(id))));
        targets.extend((0..3).map(|id| Target::Locator(Action::Mode(id))));
        targets.extend((0..6).map(|id| {
            Target::Locator(Action::PlayerSelect {
                player: id,
                position: id,
            })
        }));
        targets.extend((0..=6).map(|id| Target::Adjustment(7, ClickTarget::Button(id))));
        targets.push(Target::Adjustment(
            7,
            ClickTarget::Edit(crate::business_edit::Action::Apply),
        ));
        targets.extend((0..5).map(Target::Card));
        targets.extend((0..9).map(Target::Comparison));
        targets.extend((0..8).map(Target::Chat));
        targets.extend((0..2).map(Target::Prompt));
        targets.extend((0..2).map(Target::Quit));
        for target in targets {
            let mut input = Input::default();
            assert!(input.sample(Some(target)).is_none(), "hover: {target:?}");
            input.held = true;
            assert!(
                matches!(
                    input.sample(Some(target)),
                    Some(crate::gameplay_sound::Operation::UiLightClick)
                ),
                "press: {target:?}"
            );
            for _ in 0..20 {
                assert!(
                    input.sample(Some(target)).is_none(),
                    "hold/repeat: {target:?}"
                );
            }
            assert!(input.sample(None).is_none(), "leave/disable/hide");
            assert!(
                input.sample(Some(target)).is_none(),
                "captured held re-entry: {target:?}"
            );
            input.held = false;
            assert!(input.sample(Some(target)).is_none(), "release: {target:?}");
            input.held = true;
            assert!(
                input.sample(Some(target)).is_some(),
                "new press: {target:?}"
            );
            input = Input::default();
            assert!(input.sample(Some(target)).is_none(), "focus cancellation");
        }
    }

    #[test]
    fn city_press_click_distinguishes_buttons_panels_and_linked_records() {
        let mut input = Input {
            held: true,
            ..Default::default()
        };
        for target in [
            Target::Business(1, 0),
            Target::Business(1, 1),
            Target::Business(2, 1),
            Target::Property(2, 1),
            Target::Property(3, 1),
            Target::Property(3, 1007),
            Target::Property(3, 1008),
            Target::Prompt(0),
            Target::Prompt(1),
        ] {
            assert!(input.sample(Some(target)).is_some());
            assert!(input.sample(Some(target)).is_none());
            assert!(
                input.sample(Some(Target::MainToggle)).is_none(),
                "other visual child cannot acquire this hold"
            );
            input.held = false;
            assert!(input.sample(None).is_none());
            input.held = true;
        }
        let bounds = [[1., 2., 9., 8.], [11., 2., 19., 8.]];
        assert_eq!(button_at(Some([5., 5.]), &bounds), Some(0));
        assert_eq!(button_at(Some([15., 5.]), &bounds), Some(1));
        assert_eq!(button_at(Some([10., 5.]), &bounds), None);
        assert_eq!(button_at(None, &bounds), None);
        assert_eq!(button_at(Some([5., 5.]), &[]), None);
    }
}
