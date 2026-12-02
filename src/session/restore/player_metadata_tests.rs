//! Synthetic native streams through the public Session loader. Supplied assets
//! only construct its typed inputs; no original save or script is read here.
use crate::session::{Inputs, Policy, Session};

#[test]
#[ignore = "requires supplied executable and model assets; uses invented save bytes and opens no window"]
fn malformed_player_pairs_refuse_at_the_session_entry_before_scripts() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(check_entry)
        .unwrap()
        .join()
        .unwrap();
}

fn check_entry() {
    let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
    let executable = read("EXE");
    let image = crate::pe::PeImage::parse(&executable).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let build = read("BUILD_FILE");
    let file = crate::build_file::BuildFile::parse(&build).unwrap();
    let archive = read("ARCHIVE_BIN");
    let directory = read("ARCHIVE_DIR");
    let index = crate::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let names = std::array::from_fn(|_| Vec::new());
    let load_error = |bytes: &[u8]| {
        Session::load_original(
            Inputs {
                tree_locators: None,
                image: &image,
                board: &board,
                file: &file,
                people: crate::people::PeopleModels::load(&image, &index, &archive).unwrap(),
                vehicle_models: crate::traffic::road::models::Models::from_original(
                    &image, &index, &archive,
                )
                .unwrap(),
                transport_models: crate::traffic::models::Models::from_original(
                    &image, &index, &archive,
                )
                .unwrap(),
                road_routes: Vec::new(),
                scripts: std::path::Path::new("unread-invented-scripts"),
                parameters: "",
                era_styles: std::array::from_fn(|_| Default::default()),
                timetable: "",
                scenario: "invented",
                difficulty: 0,
                selected_character: 0,
                profile_name: b"Pine",
                character_names: &names,
            },
            Policy {
                seed: 17,
                auxiliary_prior_bytes: [0; 284],
            },
            bytes,
        )
        .err()
        .expect("incomplete synthetic save unexpectedly loaded")
    };
    let encode = |metadata: &[u8], prefix: &[u8]| {
        let mut bytes = Vec::new();
        for (tag, payload) in [
            (1u32, image.session_save_compatibility().unwrap().as_slice()),
            (0x80000, metadata),
            (0x40, prefix),
        ] {
            bytes.extend_from_slice(&tag.to_le_bytes());
            bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            bytes.extend_from_slice(payload);
        }
        bytes.extend_from_slice(&u32::MAX.to_le_bytes());
        bytes.extend_from_slice(&[0; 4]);
        bytes
    };
    let mut metadata = [0; 48];
    let mut prefix = [0; 440];
    for (setup_kind, player_kind) in [
        (1u32, 0u32),
        (3, 0),
        (u32::MAX - 1, 0),
        (0, 3),
        (0, u32::MAX),
    ] {
        metadata[4..8].copy_from_slice(&setup_kind.to_le_bytes());
        prefix[0x150..0x154].copy_from_slice(&player_kind.to_le_bytes());
        assert_eq!(
            load_error(&encode(&metadata, &prefix)),
            "saved player kind is unsupported or cannot hold its AI metadata"
        );
    }
    metadata.fill(0);
    prefix.fill(0);
    assert_eq!(
        load_error(&encode(&metadata[..47], &prefix)),
        "invalid saved player pair"
    );
    assert_eq!(
        load_error(&encode(&metadata, &prefix[..439])),
        "invalid saved player pair"
    );
    // Every supported setup/runtime combination that fits its allocation
    // passes preflight, including converted and eliminated players. These
    // deliberately incomplete streams then refuse at missing level metadata.
    for setup_kind in [0u32, 1, 2, u32::MAX] {
        for player_kind in 0u32..=2 {
            if setup_kind == 1 && player_kind == 0 {
                continue;
            }
            metadata[4..8].copy_from_slice(&setup_kind.to_le_bytes());
            prefix[0x150..0x154].copy_from_slice(&player_kind.to_le_bytes());
            assert_eq!(
                load_error(&encode(&metadata, &prefix)),
                "missing save table 2000"
            );
        }
    }
}
