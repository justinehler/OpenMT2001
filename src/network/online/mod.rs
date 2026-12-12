//! Opt-in public server directory and zero-port-forwarding TCP relay client.
//!
//! Strictly compiled out of default/public builds behind `#[cfg(feature = "online-services")]`.
//! Contains no hardcoded server URLs; callers must supply explicit directory/relay
//! addresses via [`OnlineConfig`] (CLI flags, environment, or explicit arguments).

mod directory_client;
mod relay_client;

#[cfg(test)]
mod tests;

pub use directory_client::{DirectoryClient, DirectoryError};
pub use openmt_online_services::protocol::{
    JoinMode, LobbyListResponse, LobbyListing, LobbyRegistration, RegisterResponse, RelayErrorCode,
    ValidationError, normalize_room_code,
};
pub use relay_client::{
    RelayClientProxy, RelayError, RelayHost, RelayHostForwarder, relay_join, relay_join_timeout,
};

use std::net::{SocketAddr, ToSocketAddrs};

/// Explicit opt-in configuration for online directory and relay endpoints.
///
/// Defaults to `None` for both services — no production URLs are hardcoded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OnlineConfig {
    pub directory_url: Option<String>,
    pub relay_url: Option<String>,
}

impl OnlineConfig {
    /// Parse `--directory-url <URL>` and `--relay-url <HOST:PORT>` from an argument iterator.
    pub fn from_args<I, S>(args: I) -> Result<Self, String>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut config = Self::default();
        let mut iter = args.into_iter();
        while let Some(arg) = iter.next() {
            match arg.as_ref() {
                "--directory-url" => {
                    let value = iter
                        .next()
                        .ok_or_else(|| "--directory-url requires a value".to_owned())?;
                    config.directory_url = Some(value.as_ref().to_owned());
                }
                "--relay-url" => {
                    let value = iter
                        .next()
                        .ok_or_else(|| "--relay-url requires a value".to_owned())?;
                    config.relay_url = Some(value.as_ref().to_owned());
                }
                _ => {}
            }
        }
        Ok(config)
    }

    /// Resolve the configured `relay_url` (supporting optional `tcp://` prefix) to a socket address.
    pub fn resolve_relay_addr(&self) -> Result<Option<SocketAddr>, String> {
        let Some(raw) = self.relay_url.as_deref() else {
            return Ok(None);
        };
        let stripped = raw.strip_prefix("tcp://").unwrap_or(raw).trim();
        if stripped.is_empty() {
            return Err("relay URL cannot be empty".to_owned());
        }
        if let Ok(addr) = stripped.parse::<SocketAddr>() {
            return Ok(Some(addr));
        }
        let mut resolved = stripped
            .to_socket_addrs()
            .map_err(|err| format!("failed to resolve relay address '{stripped}': {err}"))?;
        resolved
            .next()
            .map(Some)
            .ok_or_else(|| format!("relay address '{stripped}' resolved to no addresses"))
    }
}
