//! Loopback map download between two workers with synthetic map folders.
use super::*;
use crate::network::map_transfer::{CHUNK, checksum};
use std::{fs, sync::atomic::AtomicUsize};

const MAP: &str = "synthetic.lua";

/// A scripts folder with `MAPS/Multiplayer`, removed when dropped.
struct Scripts(PathBuf);
impl Scripts {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = crate::fixtures::scratch("map-download").join(format!(
            "{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&path);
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
fn missing_map_downloads_in_pieces_and_both_peers_validate_the_same_bytes() {
    // Small, exactly one piece (which ends with a zero-byte final piece),
    // two pieces plus one byte, and the maximum accepted map (513 pieces).
    for length in [
        37,
        CHUNK,
        2 * CHUNK + 1,
        crate::skirmish_maps::MAX_SOURCE_LEN as usize,
    ] {
        let map = bytes(length);
        let host_scripts = Scripts::new().with(MAP, &map);
        let client_scripts = Scripts::new();
        let peers = started(&host_scripts, &client_scripts, MAP);
        let (steps, ticket) = client_steps(&peers.join);
        assert_eq!(steps, [MapStatus::Downloading], "length {length}");
        assert_eq!(ticket.expected.unwrap().map_checksum, checksum(&map));
        // Written into the player's own multiplayer folder and installed.
        assert_eq!(
            client_scripts.read(&format!("MAPS/Multiplayer/{MAP}")),
            Some(map.clone())
        );
        assert_eq!(client_scripts.read(&format!("MAPS/{MAP}")), Some(map));
        finish_start(&peers, &client_scripts, &host_scripts);
    }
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
fn a_differing_map_asks_before_overwriting() {
    let map = bytes(3 * CHUNK);
    let host_scripts = Scripts::new().with(MAP, &map);
    // Yes: the authority's copy replaces the player's.
    let client_scripts = Scripts::new().with(MAP, b"-- a different city");
    let peers = started(&host_scripts, &client_scripts, MAP);
    wait(&peers.join, |u| {
        matches!(u, Update::Map(MapStatus::Overwrite))
    });
    peers.join.download_map().unwrap();
    let (steps, _) = client_steps(&peers.join);
    assert_eq!(steps, [MapStatus::Downloading]);
    assert_eq!(
        client_scripts.read(&format!("MAPS/{MAP}")),
        Some(map.clone())
    );
    finish_start(&peers, &client_scripts, &host_scripts);
    // No: leaving keeps the local map; the authority starts and removes this player.
    let client_scripts = Scripts::new().with(MAP, b"-- keep me");
    let peers = started(&host_scripts, &client_scripts, MAP);
    wait(&peers.join, |u| {
        matches!(u, Update::Map(MapStatus::Overwrite))
    });
    let peer = peers.join.chat_view().unwrap().local_peer;
    drop(peers.join);
    wait(&peers.host, |u| matches!(u, Update::Validated));
    let binding = peers.host.bind_world(1).unwrap();
    wait_startup_loss(&peers.host, binding, peer);
    for copy in [format!("MAPS/{MAP}"), format!("MAPS/Multiplayer/{MAP}")] {
        assert_eq!(client_scripts.read(&copy), Some(b"-- keep me".to_vec()));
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
    client_steps(&peers.1);
    assert_eq!(
        client_scripts.read(&format!("MAPS/{MAP}")),
        Some(b"-- empty".to_vec())
    );
}

#[test]
fn a_cancelled_download_leaves_the_catalog_usable() {
    let scripts = Scripts::new().with("empty.lua", b"");
    let mut download = crate::skirmish_maps::Download::create(&scripts.0, MAP).unwrap();
    download.write(&bytes(CHUNK)).unwrap();
    drop(download);
    assert_eq!(scripts.read(&format!("MAPS/Multiplayer/{MAP}")), None);
    let catalog = crate::skirmish_maps::Catalog::discover(&scripts.0).unwrap();
    assert_eq!(catalog.names(), ["empty.lua"]);
}

#[test]
fn path_traversal_map_names_are_refused() {
    for name in ["../evil.lua", "..\\evil.lua", "a/evil.lua", "C:evil.lua"] {
        let scripts = Scripts::new();
        assert!(crate::skirmish_maps::Download::create(&scripts.0, name).is_err());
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
    wait(&host, |u| matches!(u, Update::Failed(_)));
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
fn wire_robustness_download_limit_cannot_replace_launch_map_with_partial_data() {
    let scripts = Scripts::new().with(MAP, b"-- retained launch map");
    let mut download = crate::skirmish_maps::Download::create(&scripts.0, MAP).unwrap();
    let chunk = vec![255; CHUNK];
    for _ in 0..crate::skirmish_maps::MAX_SOURCE_LEN as usize / CHUNK {
        download.write(&chunk).unwrap();
    }
    assert!(download.write(&[1]).is_err());
    assert_eq!(
        fs::metadata(scripts.0.join("MAPS/Multiplayer").join(MAP))
            .unwrap()
            .len(),
        u64::from(crate::skirmish_maps::MAX_SOURCE_LEN)
    );
    drop(download);
    assert_eq!(
        scripts.read(&format!("MAPS/{MAP}")).unwrap(),
        b"-- retained launch map"
    );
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
            crate::skirmish_maps::Download::create(&scripts.0, name).is_err(),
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
