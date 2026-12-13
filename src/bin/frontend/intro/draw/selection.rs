//! `Intro::sync_management_selection`, a phase of `Intro::draw` (#99).
use super::*;
use openmt2001::stall::SenderExt;

impl Inspection {
    /// Live presentation producer shared by marker, cursor and caption targets.
    pub(super) fn pick_inspection_hover(
        &self,
        assets: &crate::selection::Assets,
        left_shift: bool,
    ) -> Result<Option<crate::selection::Hit>, String> {
        let policy = self.pick_policy();
        let mode = policy.hover_mode();
        if mode == openmt2001::picking::HoverMode::Disabled {
            return Ok(self.hovered);
        }
        self.scene_pointer()
            .filter(|_| !mode.person_pool(self.strategic, left_shift))
            .map(|point| {
                assets.try_pick_with_policy(
                    self.camera,
                    &self.scene,
                    point,
                    self.selected,
                    policy,
                    self.strategic,
                )
            })
            .transpose()
            .map(Option::flatten)
    }

    pub(in crate::intro) fn retain_operations_report(&mut self, previous: &mut Inspection) {
        self.operations = std::mem::take(&mut previous.operations);
    }

    pub(in crate::intro) fn primary_reports_admitted(&self) -> bool {
        self.main_panel_visible()
            && self.details_visible
            && self.planning.is_none()
            && !self.options_visible()
            && self.ui_graph.as_ref().is_none_or(|graph| {
                graph
                    .panel(camera_live::ui_graph::PanelId::A)
                    .is_ok_and(|panel| panel.block34c == 0)
            })
    }

    pub(super) fn committed_resident(&self) -> Option<openmt2001::render_scene::DescriptorId> {
        self.citizen.active.as_ref().map(|active| {
            let query = &active.snapshot.query;
            openmt2001::render_scene::DescriptorId {
                kind: query.kind,
                id: query.id,
            }
        })
    }

    /// 0x4c2ba0 excludes the committed descriptor in every target family.
    pub(super) fn publish_inspection_hover_colour(
        &self,
        target: Option<openmt2001::render_scene::DescriptorId>,
        mode: i32,
        ui_occupied: bool,
    ) -> Result<(), String> {
        let committed = self.committed_resident().or_else(|| {
            self.selected
                .map(|hit| crate::selection::hover_colour::property(hit.category))
        });
        self.hover_colour
            .clock
            .publish(target, committed, mode, ui_occupied)
    }

    /// CPU marker submission used by the window immediately before GPU upload.
    pub(super) fn refresh_inspection_markers(
        &mut self,
        assets: &crate::selection::Assets,
        hovered: Option<crate::selection::Hit>,
        resident_hover: Option<crate::tooltip::world::Target>,
        tick: impl Into<f64>,
    ) -> Result<Option<crate::ui::Surface>, String> {
        let tick = tick.into();
        let selected = self.committed_resident();
        let hovered_resident = match resident_hover {
            Some(crate::tooltip::world::Target::Descriptor {
                kind: kind @ (1 | 2),
                id,
            }) => Some(openmt2001::render_scene::DescriptorId { kind, id }),
            _ => None,
        };
        assets.refresh_world_marker_surface(
            &mut self.marker_state,
            [self.selected, hovered],
            &self.scene,
            crate::selection::ResidentMarkers {
                people: self.people.as_ref(),
                hits: [selected, hovered_resident],
                view: crate::people_scene::MarkerView {
                    camera: self.camera,
                    detail: u32::from(self.settings_menu.graphics.distance),
                    distance_scale: self.scene.draw_distance_scale(),
                    world_size: self.scene.world_size,
                },
                tick,
            },
            self.title_state != Some((self.selected, hovered)),
        )
    }

    /// Shared by the live draw and scene replacement paths. Hit categories
    /// index geometry; report requests carry the native property identity.
    pub(super) fn sync_property_report_selection(&mut self, blocks: &[openmt2001::board::Block]) {
        if let Some(category) = self.utility_category(blocks) {
            let report = self.block_information.as_ref().unwrap();
            let special = report.utility_categories.contains(&category)
                || report.railroad_categories.contains(&category);
            let information_only = self
                .selected
                .and_then(|hit| blocks.get(hit.category))
                .is_some_and(|block| block.kind == 0);
            self.utility_report
                .enter_property(category, special, information_only);
        } else {
            self.utility_report.select(None);
        }
    }

    pub(in crate::intro) fn sync_business_report_selection(&mut self) {
        let building = self
            .selected
            .and_then(|hit| hit.building)
            .and_then(|i| self.scene.inspection_buildings.get(i))
            .filter(|building| building_has_management_link(building));
        let selected = building.and_then(|building| building.runtime_slot);
        let record = building.and_then(|building| {
            building
                .business()
                .map(|business| &business.record)
                .or_else(|| {
                    building
                        .initialized_apartment
                        .as_ref()
                        .map(|apartment| &apartment.record)
                })
        });
        let reset_choices = self.operations.building != selected
            && record.is_some_and(|record| {
                let class = u32::from_le_bytes(record[..4].try_into().unwrap());
                let kind = u32::from_le_bytes(record[4..8].try_into().unwrap());
                // 407970/407dc0 explicitly use the full 409d20 reset for
                // these incompatible classes, including information/detail.
                self.operations.mode == 2 && class == 2
                    || self.operations.mode == 3
                        && (class == 1
                            || kind
                                == openmt2001::gameplay_values::panels::BUSINESS_CONVERSION_EXCLUDED_KIND)
            });
        self.operations.select(selected);
        if reset_choices {
            self.operations.mode = 0;
            self.operations.info = 0;
            self.operations.detail = 0;
        }
    }
}

impl Intro {
    pub(in crate::intro) fn sync_management_selection(&mut self) -> Result<(), String> {
        if let Some(view) = &mut self.inspection {
            view.sync_business_report_selection();
            let selected = view.operations.building;
            //Original report blink clock822d40 advances with25Hz logic ticks.
            view.operations.logic_tick = view.logic_tick();
            view.operations.poll();
            if let Some(menu) = &self.menu {
                let admitted = view.primary_reports_admitted()
                    && !view.strategic
                    && view.citizen.active.is_none()
                    && view.adjustment.is_none();
                if let Some(watch) = view
                    .operations
                    .activity_frame(admitted, menu.business_assets().bounds())?
                    && let Some(sender) = &view._fresh_session
                {
                    sender
                        .send(FreshRequest::WatchOperations(watch))
                        .map_err(|e| e.to_string())?;
                }
                let prompt_occupied = view.prompts.request().is_some()
                    && (view.prompts.input_captured()
                        || view.pointer.is_some_and(|point| {
                            menu.prompt_assets().input_occupied(
                                point.map(|v| v as f32 * 0.5),
                                view.live_status
                                    .as_ref()
                                    .map_or([0.; 2], |s| s.tutorial_interaction.prompt_offset()),
                            )
                        }));
                input::management::held(view, menu.business_assets(), prompt_occupied);
            }
            if view.operations.refresh
                && view.operations.pending.is_none()
                && let (Some(building), Some(sender)) = (selected, &view._fresh_session)
            {
                let (reply, answer) = mpsc::channel();
                sender
                    .stall_send(
                        FreshRequest::InspectOperations {
                            building,
                            bounds: self
                                .menu
                                .as_ref()
                                .ok_or("building menu assets missing")?
                                .business_assets()
                                .bounds(),
                            reply,
                        },
                        openmt2001::stall_site!("channel send"),
                    )
                    .map_err(|e| e.to_string())?;
                view.operations.pending = Some(answer);
                view.operations.refresh = false;
            }
            if let Some(action) = view.operations.action.take()
                && let (Some(building), Some(sender)) = (selected, &view._fresh_session)
            {
                let (reply, answer) = mpsc::channel();
                sender
                    .stall_send(
                        FreshRequest::BusinessOperation {
                            building,
                            action,
                            reply,
                        },
                        openmt2001::stall_site!("channel send"),
                    )
                    .map_err(|e| e.to_string())?;
                view.operations.action_pending = Some(answer);
            }
            if let Some(mode) = view.operations.navigation.take() {
                if mode == 1
                    && let (Some(i), Some(menu)) =
                        (view.selected.and_then(|h| h.building), &self.menu)
                {
                    view.adjustment = menu.adjustment_assets().open_for_owner(
                        &view.scene,
                        i,
                        view.live_status.as_ref().and_then(|s| s.business_owner),
                    )?;
                }
                if mode == 5
                    && let Some(hit) = view.selected
                {
                    //40889b restores the original block camera on return.
                    view.focus_category(hit.category, &self.assets.selection);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{selection::Hit, utility_report::View};
    use openmt2001::{board::Block, render_scene::Scene};

    #[test]
    fn primary_report_activity_business_survives_snapshots_and_updates_on_timer() {
        use openmt2001::primary_report_activity as activity;
        let (mut previous, _) = fixture();
        let (_, operations) = crate::business_view::candidate_input_fixture();
        previous.operations = operations;
        let mut watch = previous.operations.activity_frame(true, [0.; 4]).unwrap();
        let mut current = previous.operations.inspection.as_ref().unwrap().clone();
        current.base_value = 231.;
        current
            .report
            .summary
            .push(openmt2001::business_report::Row {
                label: 0,
                value: openmt2001::business_report::Value::Money(821.),
            });
        let mut tasks = openmt2001::timers::startup_tasks([0; 20]);
        tasks.retain(|task| u32::from_le_bytes(task[16..20].try_into().unwrap()) == 0x4baa10);
        let mut elapsed = 0;
        for step in [900, 900, 200] {
            let (mut next, _) = fixture();
            next.retain_operations_report(&mut previous);
            assert!(
                !next.operations.refresh,
                "scene transfer must not request an inspection"
            );
            openmt2001::timers::dispatch(&mut tasks, step, |_, address, _| {
                assert_eq!(address, 0x4baa10);
                activity::tick(&mut watch, false, |_| Ok(current.clone()))
            })
            .unwrap();
            next.operations.activity_frame(true, [0.; 4]).unwrap();
            elapsed += step;
            assert_eq!(
                next.operations.inspection.as_ref().unwrap().base_value,
                if elapsed < 2000 { 0. } else { 231. }
            );
            previous = next;
        }
        assert_eq!(
            previous.operations.inspection.as_ref().unwrap().report,
            current.report
        );
        previous.operations.activity_frame(false, [0.; 4]).unwrap();
        activity::tick(&mut watch, false, |_| {
            panic!("collapsed report must not sample")
        })
        .unwrap();
        previous.operations.activity_frame(true, [0.; 4]).unwrap();
        activity::tick(&mut watch, false, |_| Ok(current.clone())).unwrap();
        previous.operations.select(Some(4));
        activity::tick(&mut watch, false, |_| {
            panic!("reselected report must retire its old subscription")
        })
        .unwrap();
        assert!(watch.is_none());
        assert!(
            previous.operations.inspection.is_none(),
            "queued old-target result must be discarded"
        );
    }

    fn fixture() -> (Inspection, crate::selection::Assets) {
        let blocks = [7, 12, 19, 23, 29]
            .into_iter()
            .enumerate()
            .map(|(i, id)| Block {
                id,
                name: format!("Example property {i}"),
                text_id: 0,
                kind: u8::from(i != 4),
                center: [i as f32 * 40., 0.],
                size: [20.; 2],
                pavement_color: 0,
                flags: 0,
                street_sides: 0,
            })
            .collect();
        let assets = crate::selection::Assets::descriptor_test_assets(blocks, [0; 116]);
        let mut view = camera_live::host_primary_containing_tests::inspection_products(
            Scene::routing_test_fixture(),
            [0.; 4],
            [0.; 4],
            [0.; 4],
            crate::auction_audio::Assets::routing_test_fixture(),
            crate::transport_audio::Assets::routing_test_fixture(),
            crate::era_audio::Assets::routing_test_fixture(),
            crate::gameplay_sound::Assets::default(),
        );
        view.block_information = Some(crate::block_information::Report {
            initialized: true,
            land_rent: vec![vec![]; 52],
            utilities: crate::utility_report::Report {
                groups: Default::default(),
                total: [0.; 4],
                projections: [[0.; 4]; 4],
            },
            utility_categories: [19, 23, 34, 35],
            railroad_categories: [36, 37, 38, 39],
            railroads: None,
            owners: [0; 52],
            leases: [0; 52],
            categories: (0..52)
                .map(|i| [7, 12, 29].contains(&i).then(Vec::new))
                .collect(),
            names: vec![],
            title_colors: [0; 52],
            businesses: None,
            lease_available: [true; 52],
            build_available: [true; 52],
        });
        (view, assets)
    }

    fn resident_marker_fixture() -> (Inspection, crate::selection::Assets) {
        let (mut view, mut assets) = fixture();
        assets.marker_test_mesh();
        view.selected = None;
        view.people = Some(crate::people_scene::marker_test_layer([0.; 3]));
        view.camera = openmt2001::flyby::CameraSample {
            eye: [0., 2., -20.],
            target: [0., 2., 0.],
            up: [0., 1., 0.],
            vertical_fov: 45.,
        };
        view.scene.world_size = [1024., 768.];
        view.settings_menu.graphics.distance = 50;
        (view, assets)
    }

    fn select_resident(view: &mut Inspection) {
        let (_, snapshot) = citizen::snapshot_fixture();
        view.citizen.active = Some(citizen::Active {
            snapshot,
            first_person: false,
            prior: citizen::Return {
                controls: camera_producer::Controls::read(view),
                raw: openmt2001::camera::bank::Capture::from_records(
                    [[0; openmt2001::camera::bank::RECORD_BYTES]; 2],
                ),
                selection: None,
                details: false,
            },
        });
        // The live citizen selection reply clears the city hit.
        view.selected = None;
    }

    #[test]
    fn live_resident_marker_pick_submits_hover_and_committed_corners_without_duplicates() {
        use crate::tooltip::world::Target;
        let (mut view, assets) = resident_marker_fixture();
        let hover = crate::selection::person_pick(
            view.people.as_ref(),
            view.camera,
            &view.scene,
            50,
            [640, 480],
            true,
        )
        .unwrap();
        assert_eq!(hover, Some(Target::Descriptor { kind: 1, id: 29 }));
        let surface = view
            .refresh_inspection_markers(&assets, None, hover, 15)
            .unwrap()
            .unwrap();
        assert_eq!(surface.vertices.len(), 8 * 3);
        assert!(surface.alpha.iter().all(|&alpha| alpha == 159));
        let anchors: Vec<_> = surface
            .vertices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|vertices| [vertices[0][0], vertices[0][1], vertices[0][2]])
            .collect();
        assert_eq!(anchors.iter().filter(|p| p[1] == 0.).count(), 4);
        assert_eq!(anchors.iter().filter(|p| p[1] == 4.).count(), 4);
        assert!(anchors.iter().all(|p| p[0].abs() == 1. && p[2].abs() == 1.));
        select_resident(&mut view);
        // The snapshot fixture commits kind 2; this layer has kind 1 at the
        // same numeric id. Match both parts of descriptor identity.
        view.citizen.active.as_mut().unwrap().snapshot.query.kind = 1;
        let selected = view
            .refresh_inspection_markers(&assets, None, hover, 15)
            .unwrap()
            .unwrap();
        assert_eq!(selected.vertices.len(), 8 * 3);
        assert!(selected.alpha.iter().all(|&alpha| alpha == 255));
        assert!(
            selected
                .vertices
                .iter()
                .all(|v| v[3..6] == [0., 127. / 255., 0.])
        );
        let other = Some(Target::Descriptor { kind: 2, id: 71 });
        let both = view
            .refresh_inspection_markers(&assets, None, other, 0)
            .unwrap()
            .unwrap();
        assert_eq!(both.vertices.len(), 16 * 3);
        assert_eq!(&both.alpha[..24], &[255; 24]);
        assert_eq!(&both.alpha[24..], &[159; 24]);
        let no_shift = crate::selection::person_pick(
            view.people.as_ref(),
            view.camera,
            &view.scene,
            50,
            [640, 480],
            false,
        )
        .unwrap();
        assert_eq!(no_shift, None);
        let committed_only = view
            .refresh_inspection_markers(&assets, None, no_shift, 15)
            .unwrap()
            .unwrap();
        assert_eq!(committed_only.vertices, selected.vertices);
    }

    #[test]
    fn live_resident_markers_follow_pose_visibility_and_selection_retirement() {
        let (mut view, assets) = resident_marker_fixture();
        select_resident(&mut view);
        view.citizen.active.as_mut().unwrap().snapshot.query.kind = 1;
        let first = view
            .refresh_inspection_markers(&assets, None, None, 15)
            .unwrap()
            .unwrap();
        view.people = Some(crate::people_scene::marker_test_layer([3., 0., 0.]));
        let moved = view
            .refresh_inspection_markers(&assets, None, None, 15)
            .unwrap()
            .unwrap();
        for (a, b) in first.vertices.iter().zip(&moved.vertices) {
            assert!((b[0] - a[0] - 3.).abs() < 0.00001);
            assert_eq!(&a[1..], &b[1..]);
        }
        view.people = Some(crate::people_scene::marker_test_layer([0., 0., -50.]));
        let hidden = view
            .refresh_inspection_markers(&assets, None, None, 15)
            .unwrap()
            .unwrap();
        assert!(hidden.vertices.is_empty());
        view.people = Some(crate::people_scene::marker_test_layer([0.; 3]));
        let expanded = view
            .refresh_inspection_markers(&assets, None, None, 0)
            .unwrap()
            .unwrap();
        assert_ne!(expanded.vertices, first.vertices);
        assert_eq!(
            view.refresh_inspection_markers(&assets, None, None, 0)
                .unwrap()
                .unwrap()
                .vertices,
            expanded.vertices
        );
        view.citizen.active = None;
        view.title_state = Some((None, None));
        let cleared = view
            .refresh_inspection_markers(&assets, None, None, 0)
            .unwrap()
            .unwrap();
        assert!(cleared.vertices.is_empty());
        assert!(
            view.refresh_inspection_markers(&assets, None, None, 1)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn live_resident_hover_colour_excludes_the_committed_descriptor_and_allows_another() {
        let (mut view, _) = resident_marker_fixture();
        select_resident(&mut view);
        view.citizen.active.as_mut().unwrap().snapshot.query.kind = 1;
        let picked = crate::selection::person_pick(
            view.people.as_ref(),
            view.camera,
            &view.scene,
            50,
            [640, 480],
            true,
        )
        .unwrap();
        let Some(crate::tooltip::world::Target::Descriptor { kind, id }) = picked else {
            panic!("expected authored resident hit");
        };
        let current = openmt2001::render_scene::DescriptorId { kind, id };
        assert_eq!(view.committed_resident(), Some(current));
        for first_person in [false, true] {
            view.citizen.active.as_mut().unwrap().first_person = first_person;
            view.publish_inspection_hover_colour(Some(current), 5, false)
                .unwrap();
            view.hover_colour.clock.tick(false, true).unwrap();
            assert_eq!(view.hover_colour.clock.output().unwrap(), None);
        }
        let other = openmt2001::render_scene::DescriptorId { kind: 2, id: 71 };
        view.publish_inspection_hover_colour(Some(other), 5, false)
            .unwrap();
        view.hover_colour.clock.tick(false, true).unwrap();
        assert_eq!(
            view.hover_colour.clock.output().unwrap().map(|(id, _)| id),
            Some(other)
        );
        view.publish_inspection_hover_colour(Some(other), 5, true)
            .unwrap();
        view.hover_colour.clock.tick(false, true).unwrap();
        assert_eq!(view.hover_colour.clock.output().unwrap(), None);
        view.citizen.active = None;
        view.publish_inspection_hover_colour(Some(current), 0, false)
            .unwrap();
        view.hover_colour.clock.tick(false, true).unwrap();
        assert_eq!(
            view.hover_colour.clock.output().unwrap().map(|(id, _)| id),
            Some(current)
        );
    }

    #[test]
    fn live_resident_hover_colour_keeps_property_exclusion_and_descriptor_kind_separate() {
        let (mut view, _) = resident_marker_fixture();
        view.selected = Some(Hit {
            category: 29,
            building: None,
        });
        let property = crate::selection::hover_colour::property(29);
        view.publish_inspection_hover_colour(Some(property), 0, false)
            .unwrap();
        view.hover_colour.clock.tick(false, true).unwrap();
        assert_eq!(view.hover_colour.clock.output().unwrap(), None);
        let resident = openmt2001::render_scene::DescriptorId { kind: 1, id: 29 };
        view.publish_inspection_hover_colour(Some(resident), 0, false)
            .unwrap();
        view.hover_colour.clock.tick(false, true).unwrap();
        assert_eq!(
            view.hover_colour.clock.output().unwrap().map(|(id, _)| id),
            Some(resident)
        );
    }

    fn select_property(view: &mut Inspection, assets: &crate::selection::Assets, index: usize) {
        // This is the live hyperlink/category focus entry and the same report
        // synchronization used by draw_inspection and scene replacement.
        view.focus_category(index, assets);
        view.sync_property_report_selection(&assets.blocks);
    }

    fn choose_report(view: &mut View, tab: usize) {
        view.property_tab_count = 5;
        view.hover = Some(tab);
        assert!(view.mouse(true));
        assert!(view.mouse(false));
    }

    #[test]
    fn live_property_selection_retains_report_periods_scroll_and_offer_or_rights_mode() {
        let (mut view, assets) = fixture();
        for mode in 0..3 {
            view.utility_report = View::default();
            select_property(&mut view, &assets, 0);
            choose_report(&mut view.utility_report, 2);
            view.utility_report.previous_profit = true;
            view.utility_report.previous_efficiency = true;
            view.utility_report.scroll = 6;
            match mode {
                1 => view.utility_report.open_property_offer(7),
                2 => view.utility_report.open_property_rights(7, 0),
                _ => {}
            }
            select_property(&mut view, &assets, 1);
            assert_eq!(view.utility_report.property_tab, 2);
            assert!(!view.utility_report.details);
            assert!(view.utility_report.previous_profit);
            assert!(view.utility_report.previous_efficiency);
            assert_eq!(view.utility_report.scroll, 6);
            assert_eq!(view.utility_report.property_offer_open(), mode == 1);
            assert_eq!(view.utility_report.property_rights_open(), mode == 2);
            if mode == 1 {
                assert_eq!(
                    view.utility_report
                        .take_property_request()
                        .unwrap()
                        .category,
                    12
                );
            }
            if mode == 2 {
                assert_eq!(
                    view.utility_report.take_rights_request().unwrap().category,
                    12
                );
            }
        }
        // Periods belong to the retained property controller even when its
        // panel is temporarily replaced by another selection family.
        view.selected = None;
        view.sync_property_report_selection(&assets.blocks);
        select_property(&mut view, &assets, 0);
        assert_eq!(view.utility_report.property_tab, 2);
        assert!(view.utility_report.previous_profit);
        assert!(view.utility_report.previous_efficiency);
    }

    #[test]
    fn live_property_selection_revalidates_special_reports_and_information_only_properties() {
        let (mut view, assets) = fixture();
        select_property(&mut view, &assets, 0);
        choose_report(&mut view.utility_report, 3);
        view.utility_report.open_property_offer(7);
        select_property(&mut view, &assets, 2);
        assert_eq!(view.utility_report.property_tab, 0);
        assert!(!view.utility_report.property_offer_open());
        choose_report(&mut view.utility_report, 1);
        view.utility_report.open_property_offer(19);
        select_property(&mut view, &assets, 3);
        assert_eq!(view.utility_report.property_tab, 1);
        assert!(view.utility_report.details);
        assert!(view.utility_report.property_offer_open());
        select_property(&mut view, &assets, 1);
        assert_eq!(view.utility_report.property_tab, 0);
        assert!(!view.utility_report.details);
        assert!(!view.utility_report.property_offer_open());
        // Ordinary land report 1 and native special report 5 share the same
        // displayed tab but must not be mistaken for compatible reports.
        choose_report(&mut view.utility_report, 1);
        select_property(&mut view, &assets, 2);
        assert_eq!(view.utility_report.property_tab, 0);
        select_property(&mut view, &assets, 0);
        choose_report(&mut view.utility_report, 4);
        view.utility_report.open_property_rights(7, 0);
        select_property(&mut view, &assets, 4);
        assert_eq!(view.utility_report.property_tab, 0);
        assert!(!view.utility_report.property_rights_open());
        select_property(&mut view, &assets, 0);
        choose_report(&mut view.utility_report, 4);
        view.utility_report.open_property_rights(7, 0);
        select_property(&mut view, &assets, 1);
        view.utility_report.apply_property_status(&[12]);
        assert_eq!(view.utility_report.property_tab, 4);
        assert!(!view.utility_report.property_rights_open());
    }

    #[test]
    fn live_property_selection_retargets_offer_and_clamps_the_rebuilt_list() {
        let (mut view, assets) = fixture();
        select_property(&mut view, &assets, 0);
        view.utility_report.open_property_offer(7);
        assert!(
            view.utility_report
                .take_property_request()
                .unwrap()
                .initialize_amount
        );
        view.utility_report.apply_property_inspection(
            7,
            Ok(openmt2001::session::property::Inspection {
                category: 7,
                owned: false,
                panel: openmt2001::property_offer::Panel {
                    visible: 1,
                    amount_visible: 1,
                    action_visible: 1,
                    amount: 3210.,
                    ..Default::default()
                },
                submitted: false,
            }),
        );
        select_property(&mut view, &assets, 1);
        let request = view.utility_report.take_property_request().unwrap();
        assert_eq!(request.category, 12);
        // The Offer Price restarts at the new block's guide price (the worker
        // replaces the carried amount), instead of keeping the raised offer.
        assert!(request.initialize_amount);
        assert_eq!(
            request.panel.visible, 0,
            "hide stale admission until the new reply"
        );
        assert!(view.utility_report.property_panel_state().is_none());
        view.utility_report.close_property_offer();
        choose_report(&mut view.utility_report, 1);
        view.utility_report.scroll = 6;
        select_property(&mut view, &assets, 0);
        assert_eq!(view.utility_report.scroll, 6);
        crate::locator::Assets::routing_test_fixture().property_scroll_pointer(
            &mut view.utility_report,
            None,
            view.block_information.as_ref().unwrap(),
            7,
        );
        assert_eq!(
            view.utility_report.scroll, 0,
            "the shorter rebuilt list clamps the retained position"
        );
    }

    fn building(category: usize, slot: usize) -> openmt2001::render_scene::InspectionBuilding {
        use openmt2001::render_scene::{InspectionBuilding, SavedBusinessInspection};
        InspectionBuilding {
            category,
            category_position: 0,
            saved_slot: None,
            runtime_slot: Some(slot),
            lot: [0; 4],
            height: 1,
            kind: 0,
            quality: 0,
            saved_business: None,
            initialized_business: Some(SavedBusinessInspection {
                slot,
                record: [0; 0x220],
                owner_character: None,
                business_type: 0,
                name_text_id: 0,
                account: openmt2001::economy::BusinessAccount {
                    cost_balance: 0.,
                    balance: 0.,
                },
            }),
            initialized_apartment: None,
            saved_owner_character: None,
            camera_entrance: None,
            bounds: [[0.; 3]; 8],
            center: [0.; 3],
            radius: 0.,
            translation: [0.; 3],
        }
    }

    #[test]
    fn live_business_selection_retains_selector_information_detail_and_scroll() {
        let (mut view, _) = fixture();
        view.scene.inspection_buildings = vec![building(7, 51), building(12, 67)];
        view.selected = Some(Hit {
            category: 0,
            building: Some(0),
        });
        view.sync_business_report_selection();
        for mode in [0, 2, 3, 4] {
            view.operations.mode = mode;
            view.operations.info = 1;
            view.operations.detail = 2;
            view.operations.scroll = 8;
            view.operations.selected = Some(4);
            view.operations.refresh = false;
            let next = usize::from(view.operations.building == Some(51));
            view.selected = Some(Hit {
                category: next,
                building: Some(next),
            });
            view.sync_business_report_selection();
            assert_eq!(view.operations.building, Some([51, 67][next]));
            assert_eq!(view.operations.mode, mode);
            assert_eq!(view.operations.info, 1);
            assert_eq!(view.operations.detail, 2);
            assert_eq!(view.operations.scroll, 8);
            assert_eq!(view.operations.selected, None);
            assert!(view.operations.inspection.is_none());
            assert!(view.operations.refresh);
        }
        view.scene.inspection_buildings[0].initialized_business = None;
        view.selected = Some(Hit {
            category: 0,
            building: Some(0),
        });
        view.sync_business_report_selection();
        assert_eq!(view.operations.building, None);
    }

    #[test]
    fn live_business_selection_resets_incompatible_class_choices() {
        let (mut view, _) = fixture();
        view.scene.inspection_buildings = vec![building(7, 51), building(12, 67)];
        for (mode, class, kind) in [
            (2, 2u32, 0),
            (3, 1, 0),
            (
                3,
                0,
                openmt2001::gameplay_values::panels::BUSINESS_CONVERSION_EXCLUDED_KIND,
            ),
        ] {
            view.selected = Some(Hit {
                category: 0,
                building: Some(0),
            });
            view.sync_business_report_selection();
            view.operations.mode = mode;
            view.operations.info = 1;
            view.operations.detail = 2;
            view.scene.inspection_buildings[1] = building(12, 67);
            let business = view.scene.inspection_buildings[1]
                .initialized_business
                .as_mut()
                .unwrap();
            business.record[..4].copy_from_slice(&class.to_le_bytes());
            business.business_type = kind;
            business.record[4..8].copy_from_slice(&kind.to_le_bytes());
            if class == 2 {
                let business = view.scene.inspection_buildings[1]
                    .initialized_business
                    .take()
                    .unwrap();
                view.scene.inspection_buildings[1].initialized_apartment =
                    Some(openmt2001::render_scene::InitializedApartmentInspection {
                        slot: business.slot,
                        name_text_id: 0,
                        record: business.record,
                        owner_character: None,
                    });
            }
            view.selected = Some(Hit {
                category: 1,
                building: Some(1),
            });
            view.sync_business_report_selection();
            assert_eq!(
                (
                    view.operations.mode,
                    view.operations.info,
                    view.operations.detail
                ),
                (0, 0, 0)
            );
        }
    }
}

#[cfg(test)]
#[path = "hover_tests.rs"]
mod hover_tests;
