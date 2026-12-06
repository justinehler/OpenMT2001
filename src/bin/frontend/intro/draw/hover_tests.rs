//! Synthetic pointer rays through the hover producer used by the live draw.
use super::*;
use crate::selection::Hit;
use openmt2001::{board::Block, packed_language::PackedLanguage, render_scene};

fn fixture(committed_x: f32) -> (Inspection, crate::selection::Assets, PackedLanguage) {
    let blocks = [committed_x, 0.]
        .into_iter()
        .enumerate()
        .map(|(id, x)| Block {
            id,
            name: format!("Test property {id}"),
            text_id: 20 + id as u32,
            kind: 0,
            center: [x, 0.],
            size: [80.; 2],
            pavement_color: 0,
            flags: 0,
            street_sides: 0,
        })
        .collect();
    let mut assets = crate::selection::Assets::descriptor_test_assets(blocks, [0; 116]);
    assets.marker_test_mesh();
    let mut scene = render_scene::Scene::routing_test_fixture();
    scene.world_size = [1280., 960.];
    scene
        .inspection_buildings
        .push(render_scene::InspectionBuilding {
            category: 1,
            category_position: 0,
            runtime_slot: Some(7),
            saved_slot: None,
            lot: [0; 4],
            height: 8,
            kind: 0,
            quality: 0,
            saved_business: Some(render_scene::SavedBusinessInspection {
                slot: 3,
                record: [0; 544],
                owner_character: None,
                business_type: 0,
                name_text_id: 22,
                account: openmt2001::economy::BusinessAccount {
                    cost_balance: 0.,
                    balance: 0.,
                },
            }),
            initialized_business: None,
            initialized_apartment: None,
            saved_owner_character: None,
            camera_entrance: None,
            bounds: std::array::from_fn(|i| {
                [
                    if i & 1 == 0 { -6. } else { 6. },
                    if i & 2 == 0 { 0. } else { 12. },
                    if i & 4 == 0 { -6. } else { 6. },
                ]
            }),
            center: [0., 6., 0.],
            radius: 12.,
            translation: [0.; 3],
        });
    let mut view = camera_live::host_primary_containing_tests::inspection_products(
        scene,
        [0.; 4],
        [0.; 4],
        [0.; 4],
        crate::auction_audio::Assets::routing_test_fixture(),
        crate::transport_audio::Assets::routing_test_fixture(),
        crate::era_audio::Assets::routing_test_fixture(),
        crate::gameplay_sound::Assets::default(),
    );
    view.camera = CameraSample {
        eye: [0., 5., -100.],
        target: [0., 5., 0.],
        up: [0., 1., 0.],
        vertical_fov: 45.,
    };
    view.pointer = Some([640, 480]);
    view.world_pointer = view.pointer;
    view.selected = Some(Hit {
        category: 0,
        building: None,
    });
    let mut rows = vec![vec![]; 1117];
    rows[0] = (0..224).map(|i| i as u8).collect();
    let packed = |text: &[u8]| text.iter().map(|b| b - 32).collect();
    rows[8] = packed(b"%i / %i");
    rows[20] = packed(b"Heron lot");
    rows[21] = packed(b"Kestrel lot");
    rows[22] = packed(b"Kite stall");
    rows[1116] = packed(b"Test owner");
    (view, assets, PackedLanguage::test_rows(rows))
}

fn publish_hover(
    view: &mut Inspection,
    assets: &crate::selection::Assets,
    language: &PackedLanguage,
) -> crate::ui::Surface {
    let hovered = view.pick_inspection_hover(assets, false).unwrap();
    view.camera_focus
        .update_world(
            0,
            false,
            || Ok(hovered.map(Into::into)),
            |target| {
                crate::tooltip::world::caption(
                    target,
                    &assets.blocks,
                    &view.scene.inspection_buildings,
                    &[],
                    None,
                    language,
                )
            },
        )
        .unwrap();
    view.hovered = hovered;
    view.refresh_inspection_markers(assets, hovered, None, 7)
        .unwrap()
        .unwrap()
}

#[test]
fn neighbouring_business_hover_is_property_only_then_building_after_parent_selection() {
    // Exercise both a visible committed block and a culled committed block.
    for committed_x in [-70., -1000.] {
        let (mut view, assets, language) = fixture(committed_x);
        let frustum = crate::selection::CategoryFrustum::with_distance_scale(
            view.camera,
            view.scene.draw_distance_scale(),
            view.scene.world_size,
        )
        .unwrap();
        assert_eq!(
            frustum.category(0, [committed_x, 0.], None).unwrap().1,
            committed_x == -70.
        );
        // The same pointer really hits the business when no property is committed.
        view.selected = None;
        assert_eq!(
            view.pick_inspection_hover(&assets, false).unwrap(),
            Some(Hit {
                category: 1,
                building: Some(0)
            })
        );
        view.selected = Some(Hit {
            category: 0,
            building: None,
        });
        let committed = view.selected;
        let outside = publish_hover(&mut view, &assets, &language);
        assert_eq!(
            view.hovered,
            Some(Hit {
                category: 1,
                building: None
            })
        );
        assert_eq!(
            view.camera_focus.world_target(),
            view.hovered.map(Into::into)
        );
        assert_eq!(view.selected, committed);
        assert_eq!(
            outside.vertices.len(),
            16 * 3,
            "selected property and hover property only"
        );
        assert_eq!(&outside.alpha[..24], &[255; 24]);
        assert_eq!(&outside.alpha[24..], &[159; 24]);
        view.camera_focus.advance_world_clock(0);
        view.camera_focus.advance_world_clock(100);
        assert_eq!(
            view.camera_focus.world_caption(),
            Some(language.row(21).unwrap())
        );

        // Keep the ray fixed and commit its parent, matching the Wine calibration.
        view.selected = Some(Hit {
            category: 1,
            building: None,
        });
        let inside = publish_hover(&mut view, &assets, &language);
        assert_eq!(
            view.hovered,
            Some(Hit {
                category: 1,
                building: Some(0)
            })
        );
        assert_eq!(
            inside.vertices.len(),
            16 * 3,
            "selected property and hover building only"
        );
        assert_ne!(&outside.vertices[24..], &inside.vertices[24..]);
        assert_eq!(&inside.alpha[..24], &[255; 24]);
        assert_eq!(&inside.alpha[24..], &[159; 24]);
        view.camera_focus.advance_world_clock(0);
        view.camera_focus.advance_world_clock(100);
        let expected = b"Test owner / Kite stall"
            .iter()
            .map(|b| b - 32)
            .collect::<Vec<_>>();
        assert_eq!(view.camera_focus.world_caption(), Some(expected.as_slice()));
    }
}

#[test]
fn disabled_hover_retains_previous_target_and_empty_ground_retires_hover_only() {
    let (mut view, assets, language) = fixture(-70.);
    publish_hover(&mut view, &assets, &language);
    let previous = view.hovered;
    let mut status = crate::live_host::Status::routing_test_fixture();
    status.tutorial_controls.picking_disabled = true;
    view.live_status = Some(status);
    view.pointer = Some([0, 0]);
    view.world_pointer = view.pointer;
    assert_eq!(
        view.pick_inspection_hover(&assets, false).unwrap(),
        previous
    );
    view.live_status = None;
    let committed = view.selected;
    publish_hover(&mut view, &assets, &language);
    assert_eq!(view.hovered, None);
    assert_eq!(view.camera_focus.world_target(), None);
    assert_eq!(view.selected, committed);
}
