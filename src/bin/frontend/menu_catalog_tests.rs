use super::*;

#[test]
fn campaign_button_opens_empty_and_expanded_catalogs_through_mouse_route() {
    let scratch = tempfile::tempdir().unwrap();
    for expanded in [false, true] {
        let mut menu = Menu::routing_test_fixture(scratch.path());
        menu.single = crate::singleplayer::SinglePlayer::catalog_test_fixture();
        if expanded {
            menu.assets
                .catalog
                .register(
                    openmt2001::level_catalog::Registration {
                        id: 200731,
                        directory: b"ImaginaryCampaign".to_vec(),
                        labels: openmt2001::level_catalog::Labels::Literal {
                            title: b"An invented scenario".to_vec(),
                            description: b"An invented goal".to_vec(),
                        },
                        checksum: 0,
                    },
                    true,
                    true,
                )
                .unwrap()
                .unwrap();
        }
        menu.assets.bounds = (0..7)
            .map(|i| [20., 20. + i as f32 * 40., 150., 40. + i as f32 * 40.])
            .collect();
        menu.single_mode = true;
        menu.profile.visible = false;
        let bounds = menu.assets.bounds[1];
        let point = [(bounds[0] + bounds[2]) * 0.5, (bounds[1] + bounds[3]) * 0.5];
        menu.pointer(point);
        assert_eq!(
            menu.hit(point),
            Some(0),
            "Campaign remains enabled without stock identifiers"
        );
        menu.mouse_button(true);
        menu.mouse_button(false);
        assert!(menu.single.visible);
        assert_eq!(menu.single.count(), if expanded { 6 } else { 5 });
        assert_eq!(
            menu.single.generic_click_enabled(0),
            expanded,
            "an empty picker leaves Start disabled; an eligible expanded row enables it"
        );
    }
}
