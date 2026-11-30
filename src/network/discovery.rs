//! Small engine-only LAN advertisements. Session details still come from the
//! same read-only TCP probe as direct-IP browsing, never from UDP payloads.
use super::{DISCOVERY_PORT, Phase, lobby::worker::Selection};
use socket2::{Domain, Protocol, Socket, Type};
use std::{
    io,
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub const INTERVAL: Duration = Duration::from_secs(2);
pub const MAX_SESSIONS: usize = 16;
// Leave one of the four browser probe slots for an explicit direct-IP probe.
const MAX_PROBES: usize = 3;
const MISSED_QUERIES: u64 = 3;
const MAGIC: [u8; 4] = *b"OMTD";
// Discovery has its own version; the existing TCP protocol is unchanged.
const VERSION: u16 = 1;
const QUERY: usize = 6;
const REPLY: usize = 8;

fn query() -> [u8; QUERY] {
    let mut bytes = [0; QUERY];
    bytes[..4].copy_from_slice(&MAGIC);
    bytes[4..].copy_from_slice(&VERSION.to_le_bytes());
    bytes
}
fn endpoint(bytes: &[u8], source: SocketAddr) -> Option<SocketAddr> {
    if bytes.len() != REPLY || bytes[..QUERY] != query() || !source.is_ipv4() {
        return None;
    }
    let port = u16::from_le_bytes([bytes[6], bytes[7]]);
    (port != 0).then_some(SocketAddr::new(source.ip(), port))
}

/// Nonblocking responder, owned and pumped by the hosting lobby worker.
pub struct Responder(UdpSocket);
impl Responder {
    pub fn bind(address: SocketAddr) -> io::Result<Self> {
        let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
        socket.set_reuse_address(true)?;
        // BSD/macOS require SO_REUSEPORT for multiple local listeners. Linux
        // also permits broadcast delivery to each listener with this option.
        #[cfg(unix)]
        socket.set_reuse_port(true)?;
        socket.set_nonblocking(true)?;
        socket.bind(&address.into())?;
        Ok(Self(socket.into()))
    }
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.0.local_addr()
    }
    pub(super) fn poll(&self, phase: Phase, tcp_port: u16) {
        // One extra byte distinguishes oversized datagrams from exact ones.
        let mut bytes = [0; QUERY + 1];
        let mut reply = [0; REPLY];
        reply[..QUERY].copy_from_slice(&query());
        reply[QUERY..].copy_from_slice(&tcp_port.to_le_bytes());
        // Bound each worker pass even if the socket is flooded.
        for _ in 0..64 {
            match self.0.recv_from(&mut bytes) {
                Ok((size, source)) => {
                    if phase == Phase::Lobby && size == QUERY && bytes[..size] == query() {
                        let _ = self.0.send_to(&reply, source);
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
    }
}

/// The UI only drains snapshots. UDP traffic, TCP connection waits and probe
/// completions all live off the UI thread. Dropping this stops enumeration.
pub struct Browser {
    updates: Receiver<Vec<Selection>>,
    stop: Arc<AtomicBool>,
    worker: thread::Thread,
}
impl Browser {
    pub fn open() -> io::Result<Self> {
        Self::start(
            vec![
                (Ipv4Addr::BROADCAST, DISCOVERY_PORT).into(),
                (Ipv4Addr::LOCALHOST, DISCOVERY_PORT).into(),
            ],
            INTERVAL,
        )
    }
    /// Loopback-only configuration for synthetic integration tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_targets(targets: Vec<SocketAddr>, interval: Duration) -> io::Result<Self> {
        Self::start(targets, interval)
    }
    fn start(targets: Vec<SocketAddr>, interval: Duration) -> io::Result<Self> {
        if interval.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "zero discovery interval",
            ));
        }
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let (publish, updates) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("LAN discovery".into())
            .spawn(move || {
                if let Err(error) = enumerate(targets, interval, &publish, &stopped) {
                    eprintln!("LAN discovery: {error}");
                }
            })?;
        Ok(Self {
            updates,
            stop,
            worker: worker.thread().clone(),
        })
    }
    pub fn poll(&self) -> Option<Vec<Selection>> {
        self.updates.try_iter().last()
    }
}
impl Drop for Browser {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.worker.unpark();
    }
}

// Shared across short-lived browser workers: leaving and reopening the page
// must not overlap fresh probes with the previous worker's connection waits.
static ACTIVE_PROBES: AtomicUsize = AtomicUsize::new(0);
struct ProbeSlot;
impl ProbeSlot {
    fn acquire() -> Option<Self> {
        let mut active = ACTIVE_PROBES.load(Ordering::Relaxed);
        while active < MAX_PROBES {
            match ACTIVE_PROBES.compare_exchange_weak(
                active,
                active + 1,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return Some(Self),
                Err(current) => active = current,
            }
        }
        None
    }
}
impl Drop for ProbeSlot {
    fn drop(&mut self) {
        ACTIVE_PROBES.fetch_sub(1, Ordering::Relaxed);
    }
}

struct Entry {
    addresses: Vec<SocketAddr>,
    seen: u64,
    probed: Option<Instant>,
    selection: Option<Selection>,
    probe: Option<JoinHandle<Result<Selection, String>>>,
}
// Keep the earliest endpoint when multiple TCP probes identify one session.
// All its verified aliases refresh the same expiry clock.
fn merge_sessions(entries: &mut Vec<Entry>) -> bool {
    let mut changed = false;
    let mut first = 0;
    while first < entries.len() {
        let Some(session) = entries[first].selection.as_ref().map(|s| s.session) else {
            first += 1;
            continue;
        };
        let mut next = first + 1;
        while next < entries.len() {
            if entries[next].selection.as_ref().map(|s| s.session) == Some(session) {
                let duplicate = entries.remove(next);
                for address in duplicate.addresses {
                    if entries[first].addresses.contains(&address) {
                        continue;
                    }
                    // Keep the chosen endpoint plus recent aliases. A host can
                    // advertise arbitrarily many ports for the same session;
                    // deduplication must not turn the bounded browser into an
                    // ever-growing list. Forgotten aliases can be probed again.
                    if entries[first].addresses.len() == MAX_SESSIONS {
                        entries[first].addresses.remove(1);
                    }
                    entries[first].addresses.push(address);
                }
                entries[first].seen = entries[first].seen.max(duplicate.seen);
                changed = true;
            } else {
                next += 1;
            }
        }
        first += 1;
    }
    changed
}
fn record_reply(entries: &mut Vec<Entry>, address: SocketAddr, epoch: u64) {
    if let Some(entry) = entries.iter_mut().find(|e| e.addresses.contains(&address)) {
        entry.seen = epoch;
    } else if entries.len() < MAX_SESSIONS {
        entries.push(Entry {
            addresses: vec![address],
            seen: epoch,
            probed: None,
            selection: None,
            probe: None,
        });
    }
}
fn enumerate(
    targets: Vec<SocketAddr>,
    interval: Duration,
    publish: &SyncSender<Vec<Selection>>,
    stop: &AtomicBool,
) -> io::Result<()> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.set_nonblocking(true)?;
    socket.set_broadcast(true)?;
    let mut entries: Vec<Entry> = Vec::new();
    let mut epoch = 0u64;
    let mut next_query = Instant::now();
    let mut dirty = false;
    let mut bytes = [0; REPLY + 1];
    while !stop.load(Ordering::Relaxed) {
        if Instant::now() >= next_query {
            epoch = epoch.saturating_add(1);
            next_query = Instant::now() + interval;
            let mut index = 0;
            while index < entries.len() {
                if epoch.saturating_sub(entries[index].seen) >= MISSED_QUERIES {
                    entries.remove(index);
                    dirty = true;
                } else {
                    index += 1;
                }
            }
            for target in &targets {
                let _ = socket.send_to(&query(), target);
            }
        }
        for _ in 0..64 {
            match socket.recv_from(&mut bytes) {
                Ok((size, source)) => {
                    let Some(address) = endpoint(&bytes[..size], source) else {
                        continue;
                    };
                    record_reply(&mut entries, address, epoch);
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        for entry in &mut entries {
            if entry
                .probe
                .as_ref()
                .is_some_and(|probe| probe.is_finished())
                && let Some(probe) = entry.probe.take()
                && let Ok(Ok(selection)) = probe.join()
            {
                entry.selection = Some(selection);
                dirty = true;
            }
        }
        dirty |= merge_sessions(&mut entries);
        for entry in &mut entries {
            if entry.probe.is_none()
                && entry.probed.is_none_or(|last| last.elapsed() >= interval)
                && entry.seen == epoch
            {
                let Some(slot) = ProbeSlot::acquire() else {
                    break;
                };
                entry.probed = Some(Instant::now());
                let address = entry.addresses[0];
                match thread::Builder::new()
                    .name("LAN session probe".into())
                    .spawn(move || {
                        let _slot = slot;
                        super::lobby::worker::probe_selection(address, Duration::from_secs(1))
                    }) {
                    Ok(probe) => {
                        entry.probe = Some(probe);
                    }
                    Err(error) => eprintln!("LAN session probe: {error}"),
                }
            }
        }
        if dirty {
            let selections = entries.iter().filter_map(|e| e.selection.clone()).collect();
            if publish.try_send(selections).is_ok() {
                dirty = false;
            }
        }
        thread::park_timeout(
            Duration::from_millis(10).min(next_query.saturating_duration_since(Instant::now())),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests;
