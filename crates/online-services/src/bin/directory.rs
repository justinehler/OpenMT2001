//! Standalone OpenMT2001 public server directory binary (`openmt2001-directory`).

use openmt_online_services::directory::{DirectoryConfig, DirectoryServer};
use std::env;
use std::net::SocketAddr;
use std::process;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

fn print_usage() {
    eprintln!(
        "Usage: openmt2001-directory [OPTIONS]\n\
         \n\
         Options:\n\
         \x20 --bind <ADDR:PORT>         Listen address (env: OPENMT_DIRECTORY_BIND, default: 127.0.0.1:8080)\n\
         \x20 --ttl-secs <SECS>          Lobby expiry TTL in seconds (env: OPENMT_DIRECTORY_TTL_SECS, default: 60)\n\
         \x20 --max-lobbies <COUNT>      Maximum active lobbies (env: OPENMT_DIRECTORY_MAX_LOBBIES, default: 256)\n\
         \x20 --max-body-bytes <BYTES>   Maximum HTTP body size (default: 4096)\n\
         \x20 -h, --help                 Show this help message"
    );
}

fn parse_config() -> Result<DirectoryConfig, String> {
    let mut config = DirectoryConfig::default();

    if let Ok(val) = env::var("OPENMT_DIRECTORY_BIND") {
        config.bind_addr = val
            .parse::<SocketAddr>()
            .map_err(|e| format!("invalid OPENMT_DIRECTORY_BIND '{val}': {e}"))?;
    }
    if let Ok(val) = env::var("OPENMT_DIRECTORY_TTL_SECS") {
        let secs: u64 = val
            .parse()
            .map_err(|e| format!("invalid OPENMT_DIRECTORY_TTL_SECS '{val}': {e}"))?;
        config.lobby_ttl = Duration::from_secs(secs.max(1));
    }
    if let Ok(val) = env::var("OPENMT_DIRECTORY_MAX_LOBBIES") {
        let count: usize = val
            .parse()
            .map_err(|e| format!("invalid OPENMT_DIRECTORY_MAX_LOBBIES '{val}': {e}"))?;
        config.max_lobbies = count.max(1);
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
            "--ttl-secs" => {
                let val = args.next().ok_or("--ttl-secs requires a number")?;
                let secs: u64 = val
                    .parse()
                    .map_err(|e| format!("invalid --ttl-secs '{val}': {e}"))?;
                config.lobby_ttl = Duration::from_secs(secs.max(1));
            }
            "--max-lobbies" => {
                let val = args.next().ok_or("--max-lobbies requires a number")?;
                let count: usize = val
                    .parse()
                    .map_err(|e| format!("invalid --max-lobbies '{val}': {e}"))?;
                config.max_lobbies = count.max(1);
            }
            "--max-body-bytes" => {
                let val = args.next().ok_or("--max-body-bytes requires a number")?;
                let bytes: usize = val
                    .parse()
                    .map_err(|e| format!("invalid --max-body-bytes '{val}': {e}"))?;
                config.max_body_bytes = bytes.max(256);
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

    let server = match DirectoryServer::bind(config.clone()) {
        Ok(server) => server,
        Err(err) => {
            eprintln!("failed to bind directory on {}: {err}", config.bind_addr);
            process::exit(1);
        }
    };

    eprintln!(
        "openmt2001-directory listening on {} (ttl={}s, max_lobbies={}, max_body_bytes={})",
        server.local_addr(),
        config.lobby_ttl.as_secs(),
        config.max_lobbies,
        config.max_body_bytes,
    );
    server.serve_until(Arc::new(AtomicBool::new(false)));
}
