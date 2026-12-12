//! Standalone OpenMT2001 room-code TCP relay binary (`openmt2001-relay`).

use openmt_online_services::relay::{RelayConfig, RelayServer};
use std::env;
use std::net::SocketAddr;
use std::process;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

fn print_usage() {
    eprintln!(
        "Usage: openmt2001-relay [OPTIONS]\n\
         \n\
         Options:\n\
         \x20 --bind <ADDR:PORT>          Listen address (env: OPENMT_RELAY_BIND, default: 127.0.0.1:2312)\n\
         \x20 --max-rooms <COUNT>         Maximum active rooms (env: OPENMT_RELAY_MAX_ROOMS, default: 128)\n\
         \x20 --max-peers-per-room <N>    Maximum clients per room (default: 5)\n\
         \x20 --idle-ttl-secs <SECS>      Idle room expiry in seconds (env: OPENMT_RELAY_IDLE_TTL_SECS, default: 300)\n\
         \x20 -h, --help                  Show this help message"
    );
}

fn parse_config() -> Result<RelayConfig, String> {
    let mut config = RelayConfig::default();

    if let Ok(val) = env::var("OPENMT_RELAY_BIND") {
        config.bind_addr = val
            .parse::<SocketAddr>()
            .map_err(|e| format!("invalid OPENMT_RELAY_BIND '{val}': {e}"))?;
    }
    if let Ok(val) = env::var("OPENMT_RELAY_MAX_ROOMS") {
        let count: usize = val
            .parse()
            .map_err(|e| format!("invalid OPENMT_RELAY_MAX_ROOMS '{val}': {e}"))?;
        config.max_rooms = count.max(1);
    }
    if let Ok(val) = env::var("OPENMT_RELAY_IDLE_TTL_SECS") {
        let secs: u64 = val
            .parse()
            .map_err(|e| format!("invalid OPENMT_RELAY_IDLE_TTL_SECS '{val}': {e}"))?;
        config.idle_room_ttl = Duration::from_secs(secs.max(1));
    }

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_usage();
                process::exit(0);
            }
            "--bind" => {
                let val = args.next().ok_or("--bind requires an address")?;
                config.bind_addr = val
                    .parse::<SocketAddr>()
                    .map_err(|e| format!("invalid --bind '{val}': {e}"))?;
            }
            "--max-rooms" => {
                let val = args.next().ok_or("--max-rooms requires a number")?;
                let count: usize = val
                    .parse()
                    .map_err(|e| format!("invalid --max-rooms '{val}': {e}"))?;
                config.max_rooms = count.max(1);
            }
            "--max-peers-per-room" => {
                let val = args
                    .next()
                    .ok_or("--max-peers-per-room requires a number")?;
                let count: usize = val
                    .parse()
                    .map_err(|e| format!("invalid --max-peers-per-room '{val}': {e}"))?;
                config.max_peers_per_room = count.clamp(1, 5);
            }
            "--idle-ttl-secs" => {
                let val = args.next().ok_or("--idle-ttl-secs requires a number")?;
                let secs: u64 = val
                    .parse()
                    .map_err(|e| format!("invalid --idle-ttl-secs '{val}': {e}"))?;
                config.idle_room_ttl = Duration::from_secs(secs.max(1));
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(config)
}

fn main() {
    let config = match parse_config() {
        Ok(cfg) => cfg,
        Err(err) => {
            eprintln!("error: {err}");
            print_usage();
            process::exit(2);
        }
    };

    let server = match RelayServer::bind(config.clone()) {
        Ok(server) => server,
        Err(err) => {
            eprintln!("failed to bind relay on {}: {err}", config.bind_addr);
            process::exit(1);
        }
    };

    eprintln!(
        "openmt2001-relay listening on {} (max_rooms={}, max_peers_per_room={}, idle_ttl={}s)",
        server.local_addr(),
        config.max_rooms,
        config.max_peers_per_room,
        config.idle_room_ttl.as_secs(),
    );
    server.serve_until(Arc::new(AtomicBool::new(false)));
}
