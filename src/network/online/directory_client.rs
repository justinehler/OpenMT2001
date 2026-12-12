//! Minimal bounded HTTP/1.1 client for the OpenMT2001 server directory.

use openmt_online_services::protocol::{
    LobbyListResponse, LobbyListing, LobbyRegistration, RegisterResponse, validate_lobby_id,
};
use std::fmt;
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

/// Errors returned by [`DirectoryClient`].
#[derive(Debug)]
pub enum DirectoryError {
    InvalidUrl(String),
    InvalidInput(String),
    Io(io::Error),
    HttpStatus { status: u16, body: String },
    InvalidResponse(String),
}

impl fmt::Display for DirectoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUrl(msg) => write!(f, "invalid directory URL: {msg}"),
            Self::InvalidInput(msg) => write!(f, "invalid directory input: {msg}"),
            Self::Io(err) => write!(f, "directory I/O error: {err}"),
            Self::HttpStatus { status, body } => {
                write!(f, "directory returned HTTP {status}: {body}")
            }
            Self::InvalidResponse(msg) => write!(f, "invalid directory response: {msg}"),
        }
    }
}

impl std::error::Error for DirectoryError {}

impl From<io::Error> for DirectoryError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

/// Synchronous HTTP/1.1 client for `openmt2001-directory`.
#[derive(Clone, Debug)]
pub struct DirectoryClient {
    host_header: String,
    connect_target: String,
    base_path: String,
    timeout: Duration,
}

impl DirectoryClient {
    /// Construct a client targeting an explicit `http://host[:port]` directory URL.
    pub fn new(base_url: impl AsRef<str>) -> Result<Self, DirectoryError> {
        let raw = base_url.as_ref().trim().trim_end_matches('/');
        let Some(rest) = raw.strip_prefix("http://") else {
            return Err(DirectoryError::InvalidUrl(
                "directory URL must start with http://".to_owned(),
            ));
        };
        if rest.is_empty() || rest.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return Err(DirectoryError::InvalidUrl(
                "directory URL contains empty or control characters".to_owned(),
            ));
        }

        let (authority, path) = match rest.find('/') {
            Some(idx) => (&rest[..idx], rest[idx..].trim_end_matches('/')),
            None => (rest, ""),
        };
        if authority.is_empty() {
            return Err(DirectoryError::InvalidUrl(
                "directory URL is missing host".to_owned(),
            ));
        }
        let connect_target = if authority.starts_with('[') {
            if authority.contains("]:") {
                authority.to_owned()
            } else {
                format!("{authority}:80")
            }
        } else if authority.contains(':') {
            authority.to_owned()
        } else {
            format!("{authority}:80")
        };

        Ok(Self {
            host_header: authority.to_owned(),
            connect_target,
            base_path: path.to_owned(),
            timeout: DEFAULT_TIMEOUT,
        })
    }

    /// Override the connect/read/write timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Check `GET /healthz`.
    pub fn healthz(&self) -> Result<(), DirectoryError> {
        let (status, body) = self.request("GET", "/healthz", None, None)?;
        if status == 200 {
            Ok(())
        } else {
            Err(DirectoryError::HttpStatus { status, body })
        }
    }

    /// Register a new lobby or refresh/update an existing lobby (`POST /v1/lobbies`).
    pub fn register_or_heartbeat(
        &self,
        registration: &LobbyRegistration,
        secret_token: Option<&str>,
    ) -> Result<RegisterResponse, DirectoryError> {
        let payload = serde_json::to_vec(registration)
            .map_err(|err| DirectoryError::InvalidInput(err.to_string()))?;
        let (status, body) = self.request("POST", "/v1/lobbies", secret_token, Some(&payload))?;
        if status != 200 && status != 201 {
            return Err(DirectoryError::HttpStatus { status, body });
        }
        serde_json::from_str(&body)
            .map_err(|err| DirectoryError::InvalidResponse(format!("bad register JSON: {err}")))
    }

    /// Fetch active non-expired lobbies (`GET /v1/lobbies`).
    pub fn list_lobbies(&self) -> Result<Vec<LobbyListing>, DirectoryError> {
        let (status, body) = self.request("GET", "/v1/lobbies", None, None)?;
        if status != 200 {
            return Err(DirectoryError::HttpStatus { status, body });
        }
        let parsed: LobbyListResponse = serde_json::from_str(&body).map_err(|err| {
            DirectoryError::InvalidResponse(format!("bad lobby list JSON: {err}"))
        })?;
        Ok(parsed.lobbies)
    }

    /// Remove a registered lobby cleanly (`DELETE /v1/lobbies/{id}`).
    pub fn deregister(&self, lobby_id: &str, secret_token: &str) -> Result<(), DirectoryError> {
        validate_lobby_id(lobby_id).map_err(|err| DirectoryError::InvalidInput(err.to_string()))?;
        let path = format!("/v1/lobbies/{lobby_id}");
        let (status, body) = self.request("DELETE", &path, Some(secret_token), None)?;
        if status == 204 || status == 200 {
            Ok(())
        } else {
            Err(DirectoryError::HttpStatus { status, body })
        }
    }

    fn resolve_addr(&self) -> Result<SocketAddr, DirectoryError> {
        if let Ok(addr) = self.connect_target.parse::<SocketAddr>() {
            return Ok(addr);
        }
        self.connect_target
            .to_socket_addrs()?
            .next()
            .ok_or_else(|| {
                DirectoryError::InvalidUrl(format!(
                    "could not resolve directory host '{}'",
                    self.connect_target
                ))
            })
    }

    fn request(
        &self,
        method: &str,
        endpoint: &str,
        bearer_token: Option<&str>,
        body: Option<&[u8]>,
    ) -> Result<(u16, String), DirectoryError> {
        let addr = self.resolve_addr()?;
        let mut stream = TcpStream::connect_timeout(&addr, self.timeout)?;
        stream.set_read_timeout(Some(self.timeout))?;
        stream.set_write_timeout(Some(self.timeout))?;
        stream.set_nodelay(true)?;

        let full_path = format!("{}{}", self.base_path, endpoint);
        let mut raw = format!(
            "{method} {full_path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n",
            self.host_header
        );
        if let Some(token) = bearer_token {
            raw.push_str("Authorization: Bearer ");
            raw.push_str(token);
            raw.push_str("\r\n");
        }
        if let Some(bytes) = body {
            raw.push_str("Content-Type: application/json\r\n");
            raw.push_str(&format!("Content-Length: {}\r\n", bytes.len()));
        }
        raw.push_str("\r\n");

        stream.write_all(raw.as_bytes())?;
        if let Some(bytes) = body {
            stream.write_all(bytes)?;
        }
        stream.flush()?;

        let mut response_bytes = Vec::with_capacity(512);
        let mut chunk = [0u8; 4096];
        loop {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    if response_bytes.len() + n > MAX_RESPONSE_BYTES {
                        return Err(DirectoryError::InvalidResponse(
                            "response exceeds maximum size".to_owned(),
                        ));
                    }
                    response_bytes.extend_from_slice(&chunk[..n]);
                }
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(err) => return Err(DirectoryError::Io(err)),
            }
        }

        let Some(split) = response_bytes
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
        else {
            return Err(DirectoryError::InvalidResponse(
                "missing HTTP header terminator".to_owned(),
            ));
        };

        let headers = std::str::from_utf8(&response_bytes[..split])
            .map_err(|_| DirectoryError::InvalidResponse("non-UTF8 HTTP headers".to_owned()))?;
        let status_line = headers
            .lines()
            .next()
            .ok_or_else(|| DirectoryError::InvalidResponse("empty HTTP status line".to_owned()))?;
        let status: u16 = status_line
            .split_whitespace()
            .nth(1)
            .ok_or_else(|| DirectoryError::InvalidResponse("missing HTTP status code".to_owned()))?
            .parse()
            .map_err(|_| DirectoryError::InvalidResponse("invalid HTTP status code".to_owned()))?;
        let body_text = String::from_utf8(response_bytes[split + 4..].to_vec())
            .map_err(|_| DirectoryError::InvalidResponse("non-UTF8 response body".to_owned()))?;
        Ok((status, body_text))
    }
}
