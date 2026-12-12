//! Shared 590d98 caption owner for Navigator/world primaries and UI children.
//! This is independent of Inspection.selected and its information/markers.
use super::super::{Assets, Inspection};
#[cfg(test)]
use super::owner::Owner;
use openmt2001::render::Renderer;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Primary {
    category: usize,
    identifier: u32,
}

/// Widget identity is separate from its mutable caption identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChildKey {
    Toolbar(usize),
    MainToggle,
    MainTab(usize),
    BusinessControl(usize),
    ComparisonToggle,
    Locator(u32),
    LocatorPortrait(usize),
    Compass,
    Card,
    /// The auction announcement strip's open/close button.
    AuctionToggle,
    Time(crate::time_panel::Button),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Child {
    key: ChildKey,
    identifier: u32,
}

/// 43e040 initializes hidden, dwell0, no primary/child, empty text.
#[derive(Default)]
pub struct Focus {
    visible: bool,
    dwell: i32,
    primary: Option<Primary>,
    child: Option<Child>,
    text: Option<u32>,
    world: Option<(crate::tooltip::world::Target, Vec<u8>)>,
    world_clock: Option<u64>,
    inline: Option<Vec<u8>>,
}
impl Focus {
    /// 43e0a0 resets text and ticks. A retained UI child takes precedence over
    /// either primary; world text has already passed through its formatter.
    fn refresh(&mut self) {
        self.dwell = 0;
        self.text = None;
        if let Some(child) = self.child {
            self.text = (child.identifier != 0).then_some(child.identifier);
        } else if self.world.is_some() {
            // 43e0a0's related-business/inline primary, already formatted.
        } else if let Some(primary) = self.primary {
            self.text = Some(primary.identifier);
        } else {
            self.visible = false;
        }
    }
    /// 43e2c0. A repeat of the same descriptor does not clear a child.
    /// alternate1 is the actual Navigator producer's immediate-caption path.
    pub(crate) fn show_category(&mut self, category: usize, identifier: u32, alternate1: bool) {
        if self.primary.is_some_and(|p| p.category == category) {
            return;
        }
        self.visible = true;
        self.world = None;
        self.inline = None;
        self.primary = Some(Primary {
            category,
            identifier,
        });
        self.child = None;
        self.refresh();
        if alternate1 {
            self.dwell = 30;
        }
    }
    /// 43e370 clears the primary and related building. The UI child is retained,
    /// including when the primary was already null.
    pub fn clear_primary(&mut self) {
        self.primary = None;
        self.world = None;
        if self.child.is_none() {
            self.visible = false;
        }
        self.refresh();
    }
    /// 4c2ba0 -> 43e2c0: world descriptor plus optional related building.
    /// The same primary identity retains dwell while the pointer moves within
    /// it; only the alternate (strategic) business producer starts at30.
    pub(crate) fn show_world(
        &mut self,
        target: Option<(crate::tooltip::world::Target, Vec<u8>)>,
        alternate: bool,
    ) {
        if self.world.as_ref().map(|(hit, _)| hit) == target.as_ref().map(|(hit, _)| hit) {
            return;
        }
        if target.is_some() {
            self.primary = None;
            self.child = None;
            self.inline = None;
            self.visible = true;
        }
        self.world = target;
        self.world_clock = None;
        self.refresh();
        if alternate && self.world.is_some() {
            self.dwell = 30;
        }
    }
    pub(crate) fn world_caption(&self) -> Option<&[u8]> {
        (self.visible && self.dwell > 25 && self.child.is_none())
            .then(|| self.world.as_ref().map(|(_, text)| text.as_slice()))
            .flatten()
    }
    pub(crate) fn world_target(&self) -> Option<crate::tooltip::world::Target> {
        self.world.as_ref().map(|(hit, _)| *hit)
    }
    /// 4c2bdc..4c2bed returns on UI occupancy before either primary show or
    /// clear. Keep the descriptor, related building and dwell; UI children
    /// still have their own independent show/clear producers.
    pub(crate) fn update_world(
        &mut self,
        activity: u32,
        alternate: bool,
        pick: impl FnOnce() -> Result<Option<crate::tooltip::world::Target>, String>,
        caption: impl FnOnce(Option<crate::tooltip::world::Target>) -> Result<Option<Vec<u8>>, String>,
    ) -> Result<(), String> {
        if activity != 0 {
            return Ok(());
        }
        let target = pick()?;
        if target != self.world_target() {
            self.show_world(target.zip(caption(target)?), alternate);
        }
        Ok(())
    }
    /// Saved cities without a process UI graph still publish actual interface
    /// updates. Count those, including updates between renders, not GPU frames.
    pub(crate) fn advance_world_clock(&mut self, tick: u64) {
        if let Some(previous) = self.world_clock.replace(tick) {
            self.dwell = self.dwell.wrapping_add(tick.wrapping_sub(previous) as i32);
        }
    }
    /// 43e310, finite nonempty identifier child. Distinct widget identity
    /// resets dwell even when it happens to carry the same identifier.
    pub fn show_child(
        &mut self,
        key: ChildKey,
        identifier: u32,
        force1: bool,
    ) -> Result<(), String> {
        if identifier == 0 {
            return Err("Identifier0/inline focus child needs its real text producer".into());
        }
        if self.child.is_some_and(|c| c.key == key) && !force1 {
            // 425400/425490 change an existing compass/speed caption.
            // This is the finite set-secondary-identifier/refresh path,
            // not another child show that silently ignores the new label.
            if self.child.is_some_and(|c| c.identifier != identifier) {
                self.child.as_mut().unwrap().identifier = identifier;
                self.refresh();
            }
            return Ok(());
        }
        self.visible = true;
        self.inline = None;
        self.child = Some(Child { key, identifier });
        self.refresh();
        if force1 {
            self.dwell = 30;
        }
        Ok(())
    }
    /// 0x43e750/43e0a0: a control's literal name takes the inline text path.
    fn show_inline_child(&mut self, key: ChildKey, glyphs: Vec<u8>) {
        if self.child.is_some_and(|c| c.key == key) {
            // 43e750 changes the child's name, but 43e310 returns for the
            // retained child. Keep both prepared text and dwell until re-entry.
            return;
        }
        self.visible = true;
        self.child = Some(Child { key, identifier: 0 });
        self.inline = Some(glyphs);
        self.refresh();
    }
    fn show_player_hint(&mut self, position: usize, name: &[u8], language: &[u8]) {
        // Peer bytes absent from a short alphabet must not fail the draw caller.
        let glyphs = openmt2001::prompt_format::map_text_lossy(name, language);
        self.show_inline_child(ChildKey::LocatorPortrait(position), glyphs);
    }
    pub(crate) fn inline_caption(&self) -> Option<&[u8]> {
        (self.visible && self.dwell > 25 && self.child.is_some())
            .then_some(self.inline.as_deref())
            .flatten()
    }
    ///43e310 with actual F node identifier0/empty text; unlike a nonempty
    ///secondary this disables the label even if the primary is retained.
    #[cfg(test)]
    pub(crate) fn show_empty_panel_child(&mut self) {
        self.visible = false;
        self.child = None;
        self.inline = None;
        self.refresh();
    }
    ///43e390's conditional refresh preserves a primary category caption.
    pub fn clear_child(&mut self) {
        if self.child.take().is_some() {
            self.inline = None;
            if self.primary.is_none() && self.world.is_none() {
                self.visible = false;
            }
            self.refresh();
        }
    }
    /// 43e3b0 is signed32 wrap, not saturation or elapsed wall time.
    pub fn advance(&mut self) {
        self.dwell = self.dwell.wrapping_add(1);
    }
    pub(crate) fn retained_text_identifier(&self) -> Option<u32> {
        self.text
    }
    #[cfg(test)]
    pub(crate) fn retained_primary_identifier(&self) -> Option<u32> {
        self.primary.map(|value| value.identifier)
    }
    pub fn caption(&self) -> Option<u32> {
        (self.visible && self.dwell > 25)
            .then_some(self.text)
            .flatten()
    }
}

/// Concrete UiJoins.primary_clear operation. Its finite refresh is local
/// state/text; it has no callback into a worker, timer, or camera setter.
/// Owner is available for future *recovered* reentrant effects; none are
/// fabricated for these immutable descriptor/identifier branches.
#[cfg(test)]
pub fn primary_clear(
    view: &mut Inspection,
    assets: &Assets,
    _owner: &mut Owner,
) -> Result<(), String> {
    view.camera_focus.clear_primary();
    // Every clear refresh resets dwell, so any previously prepared draw is
    // temporarily hidden even if the child text survives in the owner.
    view.tooltip = None;
    view.tooltip_state = None;
    if let Some(identifier) = view.camera_focus.text {
        // 43e0a0 finishes the retained child text's real font measurement
        // before navigation reads raw kind. No render/worker query is used.
        assets.tooltip.measure_focus_identifier(identifier)?;
    }
    Ok(())
}

/// Actual finite producers + existing font/GPU consumer. Replace the old
/// navigator_tooltip/IconDwell block with this at that same interface pass.
/// Root must keep exactly one advance per chosen interface update boundary.
pub fn present(
    view: &mut Inspection,
    assets: &Assets,
    menu: Option<&crate::menu::Menu>,
    renderer: &Renderer,
) -> Result<(), String> {
    //F43d290 already produced/cleared the primary through its SAME owner.
    //Never pick immutable Board/Scene again in this presentation pass.
    let navigator = view
        .ui_graph
        .as_ref()
        .filter(|g| g.body(super::ui_graph::PanelId::F))
        .and_then(|g| g.upper.as_ref())
        .and_then(|s| s.focus_category().map(|i| (i, s.pointer.xy)));
    let locator = if navigator.is_none()
        && view.strategic
        && !view.toolbar_right_held
        && !view.game_options.open
        && view
            .ui_graph
            .as_ref()
            .is_none_or(|graph| graph.input(super::ui_graph::PanelId::C))
        && view.prompts.request().is_none()
        && view.adjustment.is_none()
        && view.planning.is_none()
    {
        view.pointer.and_then(|point| {
            view.locator.as_ref().and_then(|locator| {
                menu.and_then(|menu| locator.icon_tooltip_at(menu.locator_assets(), point))
            })
        })
    } else {
        None
    };
    let toolbar = menu.and_then(|menu| view.toolbar_tooltip(menu, &assets.selection.blocks));
    let panel = menu.and_then(|menu| view.panel_tooltip(menu, &assets.selection.blocks));
    let child = if let Some(panel) = panel {
        Some(panel)
    } else if let Some(hud) = view.hud_tooltip(&assets.time_panel, menu) {
        Some(hud)
    } else if let Some(action) = toolbar {
        Some((ChildKey::Toolbar(action.index()), action.tooltip()))
    } else {
        locator.map(|id| (ChildKey::Locator(id), id))
    };
    match child {
        Some((key, id)) => view.camera_focus.show_child(key, id, false)?,
        None => update_player_hint(view, assets, menu)?,
    }
    if let Some(identifier) = view.camera_focus.text {
        assets.tooltip.measure_focus_identifier(identifier)?;
    }
    //43e3b0 advances once at actual central tail, never per rendered frame.
    let point = navigator
        .map(|(_, point)| point)
        .or_else(|| view.pointer.map(crate::tooltip::pointer_anchor));
    let next = view.camera_focus.caption().zip(point);
    if next != view.tooltip_state {
        let prepared = next
            .map(|(identifier, point)| assets.tooltip.prepare(renderer, identifier, point))
            .transpose()?;
        view.tooltip = prepared;
        view.tooltip_state = next;
    }
    Ok(())
}

/// Actual portrait hit regions supply inline names; use the shared focus clock.
pub(in crate::intro) fn update_player_hint(
    view: &mut Inspection,
    assets: &Assets,
    menu: Option<&crate::menu::Menu>,
) -> Result<(), String> {
    let hint = (view.strategic
        && !view.toolbar_right_held
        && view.city_layers().hud_visible()
        && view
            .live_status
            .as_ref()
            .is_none_or(|s| !s.tutorial_controls.all_disabled)
        && !view.market_share_captures_pointer()
        && !view.options_visible()
        && !view.save_visible()
        && !view.settings_visible()
        && view.prompts.request().is_none()
        && view.adjustment.is_none()
        && view.planning.is_none()
        && !view.auction_visible()
        && !view.chat_panel.open
        && view
            .ui_graph
            .as_ref()
            .is_none_or(|g| g.input(super::ui_graph::PanelId::C)))
    .then(|| {
        let point = view.pointer?;
        let locator = view.locator.as_ref()?;
        locator.player_hint_at(menu?.locator_assets(), point)
    })
    .flatten();
    let was_inline = view.camera_focus.inline.is_some();
    if let Some((position, name)) = hint {
        view.camera_focus
            .show_player_hint(position, name, assets.ui_text.fonts().language.row(0)?);
    } else {
        view.camera_focus.clear_child();
    }
    if was_inline || view.camera_focus.inline.is_some() {
        view.tooltip = None;
        view.tooltip_state = None;
    }
    Ok(())
}

#[cfg(test)]
mod panel_tests {
    use super::{ChildKey, Focus};

    #[test]
    fn portrait_focus_caller_tolerates_unmapped_peer_bytes_and_keeps_tokens_literal() {
        for (language, expected) in [
            ((0..95).collect::<Vec<u8>>(), vec![33, 5, 83]),
            ((0..224).collect(), vec![33, 223, 5, 83]),
        ] {
            let mut focus = Focus::default();
            for _ in 0..25 {
                focus.show_player_hint(2, b"A\xff%s", &language);
                focus.advance();
                assert_eq!(focus.inline_caption(), None);
            }
            focus.show_player_hint(2, b"A\xff%s", &language);
            focus.advance();
            assert_eq!(focus.inline_caption(), Some(expected.as_slice()));
            // The real publication caller preserves dwell on an unchanged hit.
            focus.show_player_hint(2, b"A\xff%s", &language);
            assert_eq!(focus.inline_caption(), Some(expected.as_slice()));
            focus.clear_child();
            assert_eq!(focus.inline_caption(), None);
        }
    }

    #[test]
    fn portrait_name_reassignment_retains_caption_and_dwell_until_focus_change() {
        let language = (0..224).collect::<Vec<u8>>();
        let mut focus = Focus::default();
        focus.show_player_hint(2, b"Arden", &language);
        let first = focus.inline.clone().unwrap();
        for _ in 0..19 {
            focus.advance();
        }
        focus.show_player_hint(2, b"Briar", &language);
        assert_eq!(focus.dwell, 19);
        assert_eq!(focus.inline, Some(first.clone()));
        for _ in 0..7 {
            focus.advance();
        }
        assert_eq!(focus.inline_caption(), Some(first.as_slice()));
        focus.show_player_hint(2, b"Cove", &language);
        assert_eq!(focus.dwell, 26);
        assert_eq!(focus.inline_caption(), Some(first.as_slice()));
        focus.clear_child();
        focus.show_player_hint(2, b"Cove", &language);
        assert_eq!(focus.dwell, 0);
        let next = openmt2001::prompt_format::map_text_lossy(b"Cove", &language);
        assert_eq!(focus.inline, Some(next.clone()));
        for _ in 0..26 {
            focus.advance();
        }
        assert_eq!(focus.inline_caption(), Some(next.as_slice()));
    }

    fn world_target(building: Option<usize>) -> crate::tooltip::world::Target {
        crate::selection::Hit {
            category: 0,
            building,
        }
        .into()
    }

    #[test]
    fn occupied_ui_retains_world_identity_and_dwell_without_querying() {
        for strategic in [false, true] {
            let mut focus = Focus::default();
            let target = world_target(Some(0));
            focus
                .update_world(
                    0,
                    strategic,
                    || Ok(Some(target)),
                    |_| Ok(Some(b"Kiosk".to_vec())),
                )
                .unwrap();
            for _ in 0..26 {
                focus.advance();
            }
            for activity in [1, 7] {
                focus
                    .update_world(
                        activity,
                        strategic,
                        || panic!("occupied UI must not query world descriptors"),
                        |_| panic!("occupied UI must not format a new caption"),
                    )
                    .unwrap();
                assert_eq!(focus.world_target(), Some(target));
                assert_eq!(focus.world_caption(), Some(b"Kiosk".as_slice()));
                focus.advance();
            }
            // Returning to the same related building must not restart dwell.
            focus
                .update_world(
                    0,
                    strategic,
                    || Ok(Some(target)),
                    |_| panic!("same identity"),
                )
                .unwrap();
            assert_eq!(focus.world_caption(), Some(b"Kiosk".as_slice()));
            // A real city miss still clears the primary.
            focus
                .update_world(0, strategic, || Ok(None), |_| Ok(None))
                .unwrap();
            assert_eq!(focus.world_target(), None);
            assert_eq!(focus.world_caption(), None);
        }
    }

    #[test]
    fn occupied_ui_leaves_child_and_related_building_untouched() {
        let mut focus = Focus::default();
        let target = world_target(Some(0));
        focus.show_world(Some((target, b"Kiosk".to_vec())), true);
        focus.show_child(ChildKey::MainToggle, 2, true).unwrap();
        focus
            .update_world(1, false, || Ok(None), |_| Ok(None))
            .unwrap();
        assert_eq!(focus.caption(), Some(2));
        assert_eq!(focus.world_target(), Some(target));
        focus.clear_child();
        for _ in 0..26 {
            focus.advance();
        }
        assert_eq!(focus.world_caption(), Some(b"Kiosk".as_slice()));
        // Changing the related building resets normal dwell.
        focus
            .update_world(
                0,
                false,
                || Ok(Some(world_target(Some(1)))),
                |_| Ok(Some(b"Stall".to_vec())),
            )
            .unwrap();
        assert_eq!(focus.world_caption(), None);
        assert_eq!(focus.world_target(), Some(world_target(Some(1))));
    }

    #[test]
    fn fresh_process_world_caption_needs_no_media_probe_and_preserves_query_errors() {
        use crate::live_host::process_runtime::{self, Byte, Error};
        let (process, activity) =
            process_runtime::startup(&process_runtime::synthetic_loader(), "").unwrap();
        assert_eq!(
            process.byte(Byte::Media8fca98),
            Err(Error::MediaProbeUnavailable)
        );
        let mut focus = Focus::default();
        focus
            .update_world(
                activity.presentation4c2bdc(),
                false,
                || Ok(Some(world_target(None))),
                |_| Ok(Some(b"Plot".to_vec())),
            )
            .unwrap();
        assert_eq!(focus.world_target(), Some(world_target(None)));
        assert_eq!(
            focus.update_world(0, false, || Err("query failed".into()), |_| panic!()),
            Err("query failed".into())
        );
        assert_eq!(focus.world_target(), Some(world_target(None)));
    }

    #[test]
    fn hud_children_restart_dwell_on_entry_and_compass_mode_change() {
        assert_eq!(crate::time_panel::Button::Manager.tooltip(1), Some(1681));
        assert_eq!(crate::time_panel::Button::Options.tooltip(1), None);
        let mut focus = Focus::default();
        for (key, id) in [
            (ChildKey::Card, 1489),
            (ChildKey::Time(crate::time_panel::Button::Manager), 1681),
            (ChildKey::Compass, 1142),
            (ChildKey::Compass, 1143),
        ] {
            focus.show_child(key, id, false).unwrap();
            assert_eq!(focus.caption(), None);
            for _ in 0..25 {
                focus.advance();
                focus.show_child(key, id, false).unwrap();
                assert_eq!(focus.caption(), None);
            }
            focus.advance();
            assert_eq!(focus.caption(), Some(id));
        }
        focus.clear_child();
        assert_eq!(focus.caption(), None);
    }

    #[test]
    fn portrait_inline_names_wait_26_updates_and_reset_on_button_change() {
        let mut focus = Focus::default();
        let first = ChildKey::LocatorPortrait(0);
        focus.show_inline_child(first, b"Alice".to_vec());
        for _ in 0..25 {
            focus.advance();
            focus.show_inline_child(first, b"Alice".to_vec());
            assert_eq!(focus.inline_caption(), None);
        }
        focus.advance();
        assert_eq!(focus.inline_caption(), Some(b"Alice".as_slice()));
        assert_eq!(focus.caption(), None);
        focus.show_inline_child(ChildKey::LocatorPortrait(1), b"Alice".to_vec());
        assert_eq!(focus.inline_caption(), None);
        for _ in 0..26 {
            focus.advance();
        }
        assert_eq!(focus.inline_caption(), Some(b"Alice".as_slice()));
        focus
            .show_child(ChildKey::Locator(1146), 1146, false)
            .unwrap();
        assert_eq!(focus.inline_caption(), None);
        focus.show_inline_child(first, b"Carol".to_vec());
        focus.clear_child();
        assert_eq!(focus.inline_caption(), None);
    }
    #[test]
    fn saved_city_world_dwell_counts_interface_updates_between_renders() {
        let mut focus = Focus::default();
        let target = || {
            Some((
                crate::selection::Hit {
                    category: 0,
                    building: None,
                }
                .into(),
                b"HERON WALK".to_vec(),
            ))
        };
        focus.show_world(target(), false);
        focus.advance_world_clock(100);
        // Any number of renders of the same interface sample adds no dwell.
        for _ in 0..50 {
            focus.advance_world_clock(100);
        }
        assert_eq!(focus.world_caption(), None);
        focus.advance_world_clock(125);
        assert_eq!(focus.world_caption(), None);
        focus.advance_world_clock(126);
        assert!(focus.world_caption().is_some());
        focus.show_world(None, false);
        focus.advance_world_clock(200);
        focus.show_world(target(), false);
        focus.advance_world_clock(300);
        assert_eq!(focus.world_caption(), None);
        focus.advance_world_clock(326);
        assert!(focus.world_caption().is_some());
    }

    #[test]
    fn world_primary_waits_26_updates_tracks_identity_and_yields_to_panel_children() {
        let mut focus = Focus::default();
        let hit = crate::selection::Hit {
            category: 0,
            building: Some(0),
        };
        let target = || Some((hit.into(), b"ref: Kiosk".to_vec()));
        focus.show_world(target(), false);
        for _ in 0..25 {
            focus.show_world(target(), false);
            focus.advance();
            assert_eq!(focus.world_caption(), None);
        }
        focus.advance();
        assert_eq!(focus.world_caption(), Some(b"ref: Kiosk".as_slice()));
        focus.show_child(ChildKey::MainToggle, 1, false).unwrap();
        assert_eq!(focus.world_caption(), None);
        focus.clear_child();
        assert_eq!(focus.world_caption(), None);
        for _ in 0..26 {
            focus.advance();
        }
        assert!(focus.world_caption().is_some());
        focus.show_world(
            Some((
                crate::selection::Hit {
                    building: None,
                    ..hit
                }
                .into(),
                b"HERON WALK".to_vec(),
            )),
            false,
        );
        assert_eq!(focus.world_caption(), None);
        focus.show_world(None, false); // road or covered by a modal/panel
        for _ in 0..30 {
            focus.advance();
        }
        assert_eq!(focus.world_caption(), None);
        focus.show_world(target(), true); // original mode3 business path
        assert!(focus.world_caption().is_some());
        focus.clear_primary();
        assert_eq!(focus.world_caption(), None);
    }

    #[test]
    fn city_panel_children_need_26_interface_updates_and_reset_between_close_buttons() {
        let mut focus = Focus::default();
        for (key, id) in [
            (ChildKey::MainTab(0), 1157),
            (ChildKey::MainTab(4), 1161),
            (ChildKey::MainToggle, 2),
            (ChildKey::ComparisonToggle, 2),
            (ChildKey::ComparisonToggle, 1),
        ] {
            focus.show_child(key, id, false).unwrap();
            assert_eq!(focus.caption(), None);
            for _ in 0..25 {
                focus.show_child(key, id, false).unwrap();
                focus.advance();
                assert_eq!(focus.caption(), None);
            }
            focus.show_child(key, id, false).unwrap();
            focus.advance();
            assert_eq!(focus.caption(), Some(id));
        }
        focus.clear_child();
        assert_eq!(focus.caption(), None);
    }
}
