//! Loopback map download between two workers with synthetic map folders.
use super::*;
use crate::network::map_transfer::{CHUNK, checksum};
use std::fs;

const MAP: &str = "synthetic.lua";

/// A scripts folder with `MAPS/Multiplayer`, removed when dropped.
struct Scripts(PathBuf);
impl Scripts {
    fn new() -> Self {
        let path = crate::fixtures::unique_scratch("map-download");
        fs::create_dir_all(path.join("MAPS/Multiplayer")).unwrap();
        Self(path)
    }
    /// Both the picker and launch copies, as the original install has them.
    fn with(self, name: &str, bytes: &[u8]) -> Self {
        fs::write(self.0.join("MAPS/Multiplayer").join(name), bytes).unwrap();
        fs::write(self.0.join("MAPS").join(name), bytes).unwrap();
        self
    }
    fn read(&self, relative: &str) -> Option<Vec<u8>> {
        fs::read(self.0.join(relative)).ok()
    }
}
impl Drop for Scripts {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn probe_advertises_the_host_launch_map_checksum() {
    let scripts = Scripts::new().with(MAP, b"synthetic map bytes");
    let host = Handle::spawn_with_timeout(
        owner(),
        host_open(settings_for(MAP)),
        WAIT,
        Some(scripts.0.clone()),
    )
    .unwrap();
    let Update::Lobby(initial) = wait(&host, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    let probe = spawn_worker(owner(), Open::Probe(initial.address)).unwrap();
    let Update::Probed(selection) = wait(&probe, |u| matches!(u, Update::Probed(_))) else {
        panic!()
    };
    assert_eq!(
        selection.snapshot.settings.map_checksum,
        checksum(b"synthetic map bytes")
    );
}

fn bytes(length: usize) -> Vec<u8> {
    (0..length).map(|i| (i * 7 % 253) as u8).collect()
}
/// What each peer's staging would report for the map it is about to load.
fn content(settings: &Settings, scripts: &Scripts) -> network::Content {
    let name = std::str::from_utf8(&settings.map).unwrap();
    let map = crate::skirmish_maps::Catalog::discover(&scripts.0)
        .unwrap()
        .resolve(&scripts.0, name)
        .unwrap();
    let mut fingerprint = [1u8; 32];
    for (i, b) in map.bytes.iter().enumerate() {
        fingerprint[i % 32] = fingerprint[i % 32].wrapping_mul(31).wrapping_add(*b);
    }
    network::Content {
        level: settings.level,
        parameter_bits: settings.parameter_bits,
        difficulty: settings.difficulty,
        map_checksum: checksum(&map.bytes),
        fingerprint,
    }
}
fn settings_for(map: &str) -> Settings {
    Settings {
        map: map.as_bytes().to_vec(),
        ..settings()
    }
}

struct Peers {
    host: Handle,
    join: Handle,
    settings: Settings,
}
/// Host and one ready client, both with their own map folders, up to the
/// host's own Prepare.
fn open_pair(
    host_scripts: &Scripts,
    client_scripts: &Scripts,
    settings: &Settings,
) -> (Handle, Handle) {
    open_pair_with_host_scripts(Some(host_scripts), client_scripts, settings)
}
fn open_pair_with_host_scripts(
    host_scripts: Option<&Scripts>,
    client_scripts: &Scripts,
    settings: &Settings,
) -> (Handle, Handle) {
    let host = Handle::spawn_with_timeout(
        owner(),
        host_open(settings.clone()),
        WAIT,
        host_scripts.map(|s| s.0.clone()),
    )
    .unwrap();
    let Update::Lobby(initial) = wait(&host, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    let probe = spawn_worker(owner(), Open::Probe(initial.address)).unwrap();
    let Update::Probed(selection) = wait(&probe, |u| matches!(u, Update::Probed(_))) else {
        panic!()
    };
    drop(probe);
    let join = Handle::spawn_with_timeout(
        owner(),
        Open::Join {
            selection,
            name: b"Client".to_vec(),
            token: 3,
            release: crate::executable::release::Release::V1_4,
        },
        WAIT,
        Some(client_scripts.0.clone()),
    )
    .unwrap();
    wait(&join, |u| matches!(u, Update::Lobby(_)));
    join.action(Action::Ready).unwrap();
    wait(
        &host,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.start_enabled()),
    );
    host.action(Action::Start).unwrap();
    wait(&host, |u| matches!(u, Update::Prepare(_)));
    (host, join)
}
/// The pair after the host has validated its content and sent Start.
fn started(host_scripts: &Scripts, client_scripts: &Scripts, map: &str) -> Peers {
    let settings = settings_for(map);
    let (host, join) = open_pair(host_scripts, client_scripts, &settings);
    host.prepared(Ok(content(&settings, host_scripts))).unwrap();
    Peers {
        host,
        join,
        settings,
    }
}
/// Run the client to its Prepare, collecting the map steps it showed.
fn client_steps(join: &Handle) -> (Vec<MapStatus>, Ticket) {
    let mut steps = vec![];
    loop {
        match wait(join, |u| matches!(u, Update::Map(_) | Update::Prepare(_))) {
            Update::Map(status) => steps.push(status),
            Update::Prepare(ticket) => return (steps, ticket),
            _ => unreachable!(),
        }
    }
}
fn finish_start(peers: &Peers, client_scripts: &Scripts, host_scripts: &Scripts) {
    let client = content(&peers.settings, client_scripts);
    assert_eq!(client, content(&peers.settings, host_scripts));
    peers.join.prepared(Ok(client)).unwrap();
    wait(&peers.host, |u| matches!(u, Update::Validated));
    wait(&peers.join, |u| matches!(u, Update::Validated));
}

#[test]
fn downloaded_maps_never_change_supplied_source_files() {
    let scripts = Scripts::new().with(MAP, b"invented supplied map");
    for relative in [format!("MAPS/{MAP}"), format!("MAPS/Multiplayer/{MAP}")] {
        let path = scripts.0.join(relative);
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(path, permissions).unwrap();
    }
    let chunk = network::map_transfer::Chunk {
        name: MAP.as_bytes().to_vec(),
        data: b"Qx8!peer#u4".to_vec(),
        last: true,
    };
    assert!(receive_map_piece(Some(&scripts.0), &chunk).is_err());
    for relative in [format!("MAPS/{MAP}"), format!("MAPS/Multiplayer/{MAP}")] {
        let path = scripts.0.join(relative);
        assert_eq!(fs::read(&path).unwrap(), b"invented supplied map");
        assert!(fs::metadata(path).unwrap().permissions().readonly());
    }
}

#[test]
fn missing_map_downloads_are_refused_without_adding_source_files() {
    let host_scripts = Scripts::new().with(MAP, &bytes(CHUNK + 1));
    let client_scripts = Scripts::new();
    let peers = started(&host_scripts, &client_scripts, MAP);
    wait(&peers.join, |u| {
        matches!(u, Update::Map(MapStatus::WriteFailed))
    });
    assert_eq!(
        client_scripts.read(&format!("MAPS/Multiplayer/{MAP}")),
        None
    );
    assert_eq!(client_scripts.read(&format!("MAPS/{MAP}")), None);
}

#[test]
fn an_equal_local_map_starts_without_a_download() {
    let map = bytes(100);
    let host_scripts = Scripts::new().with(MAP, &map);
    let client_scripts = Scripts::new().with(MAP, &map);
    let peers = started(&host_scripts, &client_scripts, MAP);
    let (steps, _) = client_steps(&peers.join);
    assert!(steps.is_empty());
    finish_start(&peers, &client_scripts, &host_scripts);
}

#[test]
fn a_differing_map_cannot_overwrite_supplied_files_after_confirmation() {
    let host_scripts = Scripts::new().with(MAP, &bytes(CHUNK + 1));
    let client_scripts = Scripts::new().with(MAP, b"invented retained map");
    let peers = started(&host_scripts, &client_scripts, MAP);
    wait(&peers.join, |u| {
        matches!(u, Update::Map(MapStatus::Overwrite))
    });
    peers.join.download_map().unwrap();
    wait(&peers.join, |u| {
        matches!(u, Update::Map(MapStatus::WriteFailed))
    });
    for copy in [format!("MAPS/{MAP}"), format!("MAPS/Multiplayer/{MAP}")] {
        assert_eq!(
            client_scripts.read(&copy),
            Some(b"invented retained map".to_vec())
        );
    }
}

#[test]
fn a_map_missing_on_the_authority_sends_empty_lua_under_the_requested_name() {
    let host_scripts = Scripts::new().with("empty.lua", b"-- empty");
    // The authority's launch copy exists, but its picker copy has gone.
    fs::write(host_scripts.0.join("MAPS").join(MAP), b"-- launch").unwrap();
    fs::write(
        host_scripts.0.join("MAPS/Multiplayer").join(MAP),
        b"-- launch",
    )
    .unwrap();
    let client_scripts = Scripts::new();
    let settings = settings_for(MAP);
    let expected = content(&settings, &host_scripts);
    fs::remove_file(host_scripts.0.join("MAPS/Multiplayer").join(MAP)).unwrap();
    let peers = open_pair(&host_scripts, &client_scripts, &settings);
    peers.0.prepared(Ok(expected)).unwrap();
    wait(&peers.0, |u| {
        matches!(u, Update::Map(MapStatus::AuthorityMissing))
    });
    wait(&peers.1, |u| {
        matches!(u, Update::Map(MapStatus::WriteFailed))
    });
    assert_eq!(client_scripts.read(&format!("MAPS/{MAP}")), None);
}

#[test]
fn a_refused_download_leaves_the_catalog_usable() {
    let scripts = Scripts::new().with("empty.lua", b"");
    let chunk = network::map_transfer::Chunk {
        name: MAP.as_bytes().to_vec(),
        data: bytes(CHUNK),
        last: false,
    };
    assert!(receive_map_piece(Some(&scripts.0), &chunk).is_err());
    assert_eq!(scripts.read(&format!("MAPS/Multiplayer/{MAP}")), None);
    let catalog = crate::skirmish_maps::Catalog::discover(&scripts.0).unwrap();
    assert_eq!(catalog.names(), ["empty.lua"]);
}

#[test]
fn path_traversal_map_names_are_refused() {
    for name in ["../evil.lua", "..\\evil.lua", "a/evil.lua", "C:evil.lua"] {
        let scripts = Scripts::new();
        assert!(
            receive_map_piece(
                Some(&scripts.0),
                &network::map_transfer::Chunk {
                    name: name.as_bytes().to_vec(),
                    data: vec![],
                    last: true
                }
            )
            .is_err()
        );
        assert!(crate::skirmish_maps::transfer_source(&scripts.0, name).is_err());
        assert!(crate::skirmish_maps::local_checksum(&scripts.0, name).is_err());
    }
    // A host advertising such a name cannot make a joining player write it.
    let host_scripts = Scripts::new().with(MAP, b"-- host");
    let client_scripts = Scripts::new();
    let host = Handle::spawn_with_timeout(
        owner(),
        host_open(settings_for("../evil.lua")),
        WAIT,
        Some(host_scripts.0.clone()),
    )
    .unwrap();
    let Update::Failed(error) = wait(&host, |u| matches!(u, Update::Failed(_))) else {
        panic!()
    };
    assert!(
        error.contains("unsafe or excluded Skirmish map basename"),
        "{error}"
    );
    drop(host);
    // Simulate a forged advertisement without a local filesystem: clients
    // still reject an unsafe name before attempting to download or write it.
    let (host, join) =
        open_pair_with_host_scripts(None, &client_scripts, &settings_for("../evil.lua"));
    let mut forged = content(&settings_for(MAP), &host_scripts);
    forged.map_checksum = 1;
    host.prepared(Ok(forged)).unwrap();
    let Update::Failed(error) = wait(&join, |u| matches!(u, Update::Failed(_))) else {
        panic!()
    };
    assert!(error.contains("Refused the connected map"), "{error}");
    // The host leaves that player out and starts without them.
    wait(&host, |u| matches!(u, Update::Validated));
    assert!(!client_scripts.0.join("evil.lua").exists());
    assert!(!client_scripts.0.join("MAPS/evil.lua").exists());

    // An authority serves only the selected map, whatever a client asks for.
    let client_scripts = Scripts::new().with(MAP, b"-- host");
    let peers = started(&host_scripts, &client_scripts, MAP);
    client_steps(&peers.join);
    let authority = {
        let state = peers.join.owner.lock().unwrap();
        Connection {
            attempt: peers.join.attempt,
            slot: 0,
            identity: state.peers[0].as_ref().unwrap().identity,
        }
    };
    peers
        .join
        .owner
        .send(authority, Message::MapRequest(b"../../evil.lua".to_vec()))
        .unwrap();
    // Only the requester is disconnected; the host can finish startup.
    wait(&peers.host, |u| matches!(u, Update::Validated));
    assert!(peers.host.failure.lock().unwrap().is_none());
    assert_eq!(peers.host.owner.phase(), Ok(network::Phase::Starting));
}

#[test]
fn wire_robustness_oversized_download_cannot_change_supplied_files() {
    let scripts = Scripts::new().with(MAP, b"invented retained map");
    let chunk = network::map_transfer::Chunk {
        name: MAP.as_bytes().to_vec(),
        data: vec![255; crate::skirmish_maps::MAX_SOURCE_LEN as usize + 1],
        last: true,
    };
    assert!(receive_map_piece(Some(&scripts.0), &chunk).is_err());
    for copy in [format!("MAPS/{MAP}"), format!("MAPS/Multiplayer/{MAP}")] {
        assert_eq!(scripts.read(&copy), Some(b"invented retained map".to_vec()));
    }
}

#[test]
fn wire_robustness_peer_paths_are_rejected_before_any_map_file_is_opened() {
    let scripts = Scripts::new().with(MAP, b"-- retained map");
    for name in [
        "../escape.lua",
        "..\\escape.lua",
        "/escape.lua",
        "C:\\escape.lua",
        "a/b.lua",
        "a\\b.lua",
        "CON.lua",
        "LPT1.lua",
        "bad\0.lua",
        ".hidden.lua",
        "bad%.lua",
        "test.lua:stream",
        "test.lua.",
    ] {
        assert!(
            receive_map_piece(
                Some(&scripts.0),
                &network::map_transfer::Chunk {
                    name: name.as_bytes().to_vec(),
                    data: vec![],
                    last: true
                }
            )
            .is_err(),
            "{name:?}"
        );
        assert!(
            crate::skirmish_maps::transfer_source(&scripts.0, name).is_err(),
            "{name:?}"
        );
    }
    assert_eq!(
        scripts.read(&format!("MAPS/{MAP}")).unwrap(),
        b"-- retained map"
    );
    assert_eq!(
        fs::read_dir(scripts.0.join("MAPS/Multiplayer"))
            .unwrap()
            .count(),
        1
    );
}
