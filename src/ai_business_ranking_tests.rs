//! Authored ranking state; no original files or captured player data.
use super::*;

fn empty_image() -> Vec<u8> {
    let mut bytes = vec![0; 0x78];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x40);
    bytes[0x40..0x44].copy_from_slice(b"PE\0\0");
    bytes[0x44..0x46].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x54..0x56].copy_from_slice(&32u16.to_le_bytes());
    bytes[0x58..0x5a].copy_from_slice(&0x10bu16.to_le_bytes());
    bytes
}

#[test]
fn zero_divisor_skips_choice_retains_probe_state_and_draw_then_can_choose_again() {
    use crate::game_data::{ai_behaviour::*, test_support::*};
    let bytes = empty_image();
    let mut data = session_defaults();
    author(
        &mut data,
        CANDIDATE_PARAMETERS,
        crate::gameplay_values::ai::CANDIDATE_PARAMETERS,
    );
    author(
        &mut data,
        PROFILE_FACTORS,
        ProfileFactors {
            rows: std::array::from_fn(|_| FactorRow {
                fallback: 50.0,
                characters: [50.0; 10],
            }),
        },
    );
    let image = PeImage::with_test_game_data(&bytes, data).unwrap();
    let mut rows = [[0; 116]; 45];
    rows[0][0x30] = 1;
    put(&mut rows[0], 0x3c, 1);
    rows[0][0x4c] = 1;
    rows[0][0x5c] = 10;
    let catalog = BusinessCatalog::from_rows(rows);
    let products = [[[0; 2]; 6]; 45];
    let commodities = [[0; 28]; 32];
    let categories = [[0; 380]; 52];
    let counts = [0; 52 * 45];
    let mut demand = [[0; 264]; 33];
    put(&mut demand[0], 4, 17);
    let residents = crate::economy::ResidentAccounts {
        active_count: 0,
        nodes: vec![],
        accounts: vec![],
    };
    let w = World {
        image: &image,
        catalog: &catalog,
        products: &products,
        commodities: &commodities,
        categories: &categories,
        buildings: &[],
        businesses: &[],
        counts: &counts,
        demand: &demand,
        residents: &residents,
        time: Time { hour: 0, year: 0 },
    };
    let mut player = Player {
        reference: 1,
        bytes: vec![0; 0x1e50],
        auxiliaries: vec![],
    };
    player.bytes[0xb58] = 1;
    put(&mut player.bytes, 0x224, 7);
    put(&mut player.bytes, 0x228, 214013);
    put(&mut player.bytes, 0x22c, 2531011);
    let mut profiles = [[0; 0x650]];
    profiles[0][0x5ba] = 255; // One candidate => limit -1 => divisor zero.
    for preference in [255, 255, 100] {
        profiles[0][0x5ba] = preference;
        let mut expected = player.bytes.clone();
        let mut probes = 0;
        let chosen = rank(&mut player, &profiles, -1, &w, |p, _| {
            probes += 1;
            assert_eq!(word(&p.bytes, 0xb90), 0);
            // Planner writes and its own RNG draw must survive recovery.
            put(&mut p.bytes, 0xb64, 123);
            next(p);
            expected.clone_from(&p.bytes);
            let state = word(&expected, 0x224)
                .wrapping_mul(214013)
                .wrapping_add(2531011);
            put(&mut expected, 0x224, state);
            Ok(true)
        })
        .unwrap();
        assert_eq!(chosen, if preference == 255 { -1 } else { 0 });
        assert_eq!(probes, 1, "no fallback probe after the invalid divisor");
        assert_eq!(
            player.bytes, expected,
            "only the final RNG draw follows the probe"
        );
        assert_eq!(&player.bytes[0xb77..0xb7a], &[0; 3]);
    }
}
