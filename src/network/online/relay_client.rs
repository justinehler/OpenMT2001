//! Zero-port-forwarding TCP relay client helpers (`RelayHost`, `relay_join`, and
//! transparent loopback bridges for `network::transport::Owner`).

use openmt_online_services::protocol::{
    HOST_TOKEN_LEN, RelayErrorCode, RelayFrame, RelayFrameReader, normalize_room_code,
    read_relay_frame, write_relay_frame,
};
use openmt_online_services::relay::splice_bidirectional;
use std::fmt;
use std::io;
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const DEFAULT_RELAY_TIMEOUT: Duration = Duration::from_secs(10);

/// Errors returned by [`RelayHost`] and [`relay_join`].
#[derive(Debug)]
pub enum RelayError {
    InvalidRoomCode,
    Rejected(RelayErrorCode),
    Protocol(&'static str),
    Io(io::Error),
}

impl fmt::Display for RelayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRoomCode => write!(f, "invalid relay room code"),
            Self::Rejected(code) => write!(f, "relay rejected request: {code}"),
            Self::Protocol(msg) => write!(f, "relay protocol error: {msg}"),
            Self::Io(err) => write!(f, "relay I/O error: {err}"),
        }
    }
}

impl std::error::Error for RelayError {}

impl From<io::Error> for RelayError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

/// Host control handle for a relay room.
///
/// The host never opens a public listening port: it maintains one outbound
/// control connection to the relay and opens a fresh outbound `TcpStream` per
/// joining peer via [`RelayHost::accept_stream`].
pub struct RelayHost {
    relay_addr: SocketAddr,
    room_code: String,
    host_token: [u8; HOST_TOKEN_LEN],
    control: TcpStream,
    /// Keeps a control frame that arrived in pieces across short poll timeouts.
    control_reader: RelayFrameReader,
    io_timeout: Duration,
}

impl RelayHost {
    /// Open a room on `relay_addr` with the default timeout and peer capacity.
    pub fn create_room(relay_addr: SocketAddr) -> Result<Self, RelayError> {
        Self::create_room_with_options(relay_addr, 0, DEFAULT_RELAY_TIMEOUT)
    }

    /// Open a room on `relay_addr` with explicit peer cap (`0` = server default) and timeout.
    pub fn create_room_with_options(
        relay_addr: SocketAddr,
        max_peers: u8,
        timeout: Duration,
    ) -> Result<Self, RelayError> {
        let mut control = TcpStream::connect_timeout(&relay_addr, timeout)?;
        control.set_read_timeout(Some(timeout))?;
        control.set_write_timeout(Some(timeout))?;
        control.set_nodelay(true)?;

        write_relay_frame(&mut control, &RelayFrame::CreateRoom { max_peers })?;
        match read_relay_frame(&mut control)? {
            RelayFrame::RoomCreated {
                room_code,
                host_token,
            } => {
                control.set_read_timeout(None)?;
                Ok(Self {
                    relay_addr,
                    room_code,
                    host_token,
                    control,
                    control_reader: RelayFrameReader::new(),
                    io_timeout: timeout,
                })
            }
            RelayFrame::Error { code } => Err(RelayError::Rejected(code)),
            _ => Err(RelayError::Protocol("unexpected reply to CreateRoom")),
        }
    }

    /// Human-friendly room code assigned by the relay (e.g. `ABCD-23`).
    pub fn room_code(&self) -> &str {
        &self.room_code
    }

    /// Relay server address this room is attached to.
    pub fn relay_addr(&self) -> SocketAddr {
        self.relay_addr
    }

    /// Keep an idle room alive on the relay.
    pub fn send_heartbeat(&mut self) -> Result<(), RelayError> {
        self.control.set_write_timeout(Some(self.io_timeout))?;
        write_relay_frame(&mut self.control, &RelayFrame::Heartbeat)?;
        Ok(())
    }

    /// Wait for the next joining client and return a standard `TcpStream` spliced to that client.
    pub fn accept_stream(&mut self) -> Result<TcpStream, RelayError> {
        self.control.set_read_timeout(None)?;
        loop {
            if let Some(pair_id) = self.next_incoming_peer()? {
                return self.open_peer_stream(pair_id);
            }
        }
    }

    /// Wait up to `timeout` for a joining client; returns `Ok(None)` if no peer arrived in time.
    ///
    /// A control frame that arrives in pieces is kept for the next call, so a
    /// short `timeout` never loses the relay's framing.
    pub fn accept_stream_timeout(
        &mut self,
        timeout: Duration,
    ) -> Result<Option<TcpStream>, RelayError> {
        self.control.set_read_timeout(Some(timeout))?;
        match self.next_incoming_peer()? {
            Some(pair_id) => self.open_peer_stream(pair_id).map(Some),
            None => Ok(None),
        }
    }

    /// Read the control stream once: the pair id of the next incoming peer, or
    /// `None` if the read timed out first.
    fn next_incoming_peer(&mut self) -> Result<Option<u64>, RelayError> {
        match self.control_reader.read(&mut self.control)? {
            Some(RelayFrame::IncomingPeer { pair_id }) => Ok(Some(pair_id)),
            Some(RelayFrame::Error { code }) => Err(RelayError::Rejected(code)),
            Some(_) => Err(RelayError::Protocol(
                "unexpected frame on host control stream",
            )),
            None => Ok(None),
        }
    }

    fn open_peer_stream(&self, pair_id: u64) -> Result<TcpStream, RelayError> {
        let mut data = TcpStream::connect_timeout(&self.relay_addr, self.io_timeout)?;
        data.set_read_timeout(Some(self.io_timeout))?;
        data.set_write_timeout(Some(self.io_timeout))?;
        data.set_nodelay(true)?;

        write_relay_frame(
            &mut data,
            &RelayFrame::AcceptPeer {
                pair_id,
                host_token: self.host_token,
            },
        )?;
        match read_relay_frame(&mut data)? {
            RelayFrame::Paired => {
                data.set_read_timeout(None)?;
                data.set_write_timeout(None)?;
                Ok(data)
            }
            RelayFrame::Error { code } => Err(RelayError::Rejected(code)),
            _ => Err(RelayError::Protocol("unexpected reply to AcceptPeer")),
        }
    }

    /// Explicitly close the control stream, causing the relay to remove the room.
    pub fn close(self) {
        let _ = self.control.shutdown(Shutdown::Both);
    }
}

/// Join a relay room by code and return a standard `TcpStream` spliced to the host.
pub fn relay_join(relay_addr: SocketAddr, room_code: &str) -> Result<TcpStream, RelayError> {
    relay_join_timeout(relay_addr, room_code, DEFAULT_RELAY_TIMEOUT)
}

/// Join a relay room by code with an explicit connection/pairing timeout.
pub fn relay_join_timeout(
    relay_addr: SocketAddr,
    room_code: &str,
    timeout: Duration,
) -> Result<TcpStream, RelayError> {
    let normalized = normalize_room_code(room_code).map_err(|_| RelayError::InvalidRoomCode)?;
    let mut stream = TcpStream::connect_timeout(&relay_addr, timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    stream.set_nodelay(true)?;

    write_relay_frame(
        &mut stream,
        &RelayFrame::JoinRoom {
            room_code: normalized,
        },
    )?;

    match read_relay_frame(&mut stream)? {
        RelayFrame::Paired => {
            stream.set_read_timeout(None)?;
            stream.set_write_timeout(None)?;
            Ok(stream)
        }
        RelayFrame::Error { code } => Err(RelayError::Rejected(code)),
        _ => Err(RelayError::Protocol("unexpected reply to JoinRoom")),
    }
}

/// Background host-side bridge that forwards every accepted relay stream into a
/// local loopback `network::transport::Owner::listen` socket without modifying
/// the core transport implementation.
pub struct RelayHostForwarder {
    room_code: String,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl RelayHostForwarder {
    /// Start forwarding incoming relay peers for `relay_host` to `local_host_addr`.
    pub fn start(mut relay_host: RelayHost, local_host_addr: SocketAddr) -> Self {
        let room_code = relay_host.room_code().to_owned();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);

        let join = thread::spawn(move || {
            while !stop_flag.load(Ordering::SeqCst) {
                match relay_host.accept_stream_timeout(Duration::from_millis(25)) {
                    Ok(Some(relay_stream)) => {
                        thread::spawn(move || {
                            if let Ok(local_stream) =
                                TcpStream::connect_timeout(&local_host_addr, Duration::from_secs(5))
                            {
                                let _ = local_stream.set_nodelay(true);
                                splice_bidirectional(relay_stream, local_stream);
                            }
                        });
                    }
                    Ok(None) => {}
                    Err(_) => break,
                }
            }
            relay_host.close();
        });

        Self {
            room_code,
            stop,
            join: Some(join),
        }
    }

    /// Room code clients should join.
    pub fn room_code(&self) -> &str {
        &self.room_code
    }

    /// Stop accepting new relay peers and close the relay room.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for RelayHostForwarder {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Local loopback single-connection proxy for `network::transport::Owner::connect`.
///
/// Dials the relay room first so bad room codes fail immediately, then exposes a
/// loopback address that splices directly into the paired relay `TcpStream`.
pub struct RelayClientProxy {
    local_addr: SocketAddr,
    join: Option<JoinHandle<()>>,
}

impl RelayClientProxy {
    /// Join `room_code` on `relay_addr` and prepare a local loopback endpoint for `Owner::connect`.
    pub fn connect(
        relay_addr: SocketAddr,
        room_code: &str,
        timeout: Duration,
    ) -> Result<Self, RelayError> {
        let relay_stream = relay_join_timeout(relay_addr, room_code, timeout)?;
        let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))?;
        let local_addr = listener.local_addr()?;

        let join = thread::spawn(move || {
            if let Ok((local_stream, _)) = listener.accept() {
                let _ = local_stream.set_nodelay(true);
                splice_bidirectional(local_stream, relay_stream);
            }
        });

        Ok(Self {
            local_addr,
            join: Some(join),
        })
    }

    /// Loopback address to pass to `Owner::connect`.
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }
}

impl Drop for RelayClientProxy {
    fn drop(&mut self) {
        if let Some(handle) = self.join.take() {
            drop(handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openmt_online_services::protocol::encode_relay_frame;
    use std::io::Write;
    use std::time::Instant;

    /// A relay that sends its control frame a byte at a time, slower than the
    /// host's poll timeout, as a congested or distant link may.
    #[test]
    fn a_control_frame_split_across_poll_timeouts_still_opens_the_peer_stream() {
        let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))).unwrap();
        let relay_addr = listener.local_addr().unwrap();
        let token = [7u8; HOST_TOKEN_LEN];
        let relay = thread::spawn(move || {
            let (mut control, _) = listener.accept().unwrap();
            control.set_nodelay(true).unwrap();
            assert_eq!(
                read_relay_frame(&mut control).unwrap(),
                RelayFrame::CreateRoom { max_peers: 0 }
            );
            write_relay_frame(
                &mut control,
                &RelayFrame::RoomCreated {
                    room_code: "ABCD-23".to_owned(),
                    host_token: token,
                },
            )
            .unwrap();
            for byte in encode_relay_frame(&RelayFrame::IncomingPeer {
                pair_id: 0x0A0B_0C0D,
            })
            .unwrap()
            {
                control.write_all(&[byte]).unwrap();
                control.flush().unwrap();
                thread::sleep(Duration::from_millis(30));
            }
            let (mut data, _) = listener.accept().unwrap();
            assert_eq!(
                read_relay_frame(&mut data).unwrap(),
                RelayFrame::AcceptPeer {
                    pair_id: 0x0A0B_0C0D,
                    host_token: token,
                }
            );
            write_relay_frame(&mut data, &RelayFrame::Paired).unwrap();
            (control, data)
        });

        let mut host = RelayHost::create_room(relay_addr).unwrap();
        let started = Instant::now();
        let mut polls = 0u32;
        let stream = loop {
            match host
                .accept_stream_timeout(Duration::from_millis(5))
                .unwrap()
            {
                Some(stream) => break stream,
                None => polls += 1,
            }
            assert!(started.elapsed() < Duration::from_secs(10), "never arrived");
        };
        assert!(polls > 3, "the frame was never split across polls");
        drop(stream);
        drop(relay.join().unwrap());
    }
}
