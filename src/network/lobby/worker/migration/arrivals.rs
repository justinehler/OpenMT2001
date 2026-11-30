//! Standby connections whose Resume has not fully arrived, read side by side
//! so that a silent one delays nobody.
use super::codec;
use std::{
    io::{ErrorKind, Read},
    net::{IpAddr, Ipv4Addr, TcpStream},
    time::{Duration, Instant},
};

/// Resume has a fixed 13-byte payload.
pub(super) const RESUME: usize = codec::HEADER + 13;
/// Unfinished connections held at once, well above the number of seats.
const HELD: usize = 64;
/// Accepted per poll, so a stream of new connections cannot stop the reading.
const BATCH: usize = 32;

struct Pending {
    socket: TcpStream,
    address: IpAddr,
    bytes: [u8; RESUME],
    filled: usize,
    end: Instant,
}
impl Pending {
    /// Read what is here, never past the Resume: later standby messages stay
    /// unread. `Ok(true)` when it is complete.
    fn fill(&mut self) -> std::io::Result<bool> {
        while self.filled < RESUME {
            match self.socket.read(&mut self.bytes[self.filled..]) {
                Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
                Ok(count) => self.filled += count,
                Err(error) if error.kind() == ErrorKind::Interrupted => (),
                Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(false),
                Err(error) => return Err(error),
            }
        }
        Ok(true)
    }
}

/// Unfinished connections in the order they were accepted.
#[derive(Default)]
pub(super) struct Arrivals(Vec<Pending>);
impl Arrivals {
    /// Accept and read without blocking, returning each connection whose Resume
    /// is now complete. An unfinished one is dropped after `timeout`, or sooner
    /// to keep no more than `HELD`.
    pub fn poll<E>(
        &mut self,
        mut accept: impl FnMut() -> Result<Option<TcpStream>, E>,
        timeout: Duration,
    ) -> Result<Vec<(TcpStream, [u8; RESUME])>, E> {
        for _ in 0..BATCH {
            let Some(socket) = accept()? else { break };
            // A connection already reset has no address but may hold bytes.
            let address = socket
                .peer_addr()
                .map_or(Ipv4Addr::UNSPECIFIED.into(), |peer| peer.ip());
            self.0.push(Pending {
                socket,
                address,
                bytes: [0; RESUME],
                filled: 0,
                end: Instant::now() + timeout,
            });
        }
        let mut complete = Vec::new();
        for mut pending in std::mem::take(&mut self.0) {
            match pending.fill() {
                Ok(true) => complete.push((pending.socket, pending.bytes)),
                Ok(false) if Instant::now() < pending.end => self.0.push(pending),
                _ => (),
            }
        }
        while self.0.len() > HELD {
            let addresses: Vec<_> = self.0.iter().map(|pending| pending.address).collect();
            self.0.remove(evicted(&addresses));
        }
        Ok(complete)
    }
}

/// The oldest connection of whichever address holds the most, so that one
/// address opening many cannot push out another's only connection.
fn evicted(addresses: &[IpAddr]) -> usize {
    let mut worst = (0, 0);
    for (index, address) in addresses.iter().enumerate() {
        let held = addresses.iter().filter(|&other| other == address).count();
        if held > worst.1 {
            worst = (index, held);
        }
    }
    worst.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crowding_address_cannot_push_out_a_lone_connection() {
        let [player, stranger, other] = [1, 2, 3].map(|n| IpAddr::from([10, 0, 0, n]));
        assert_eq!(evicted(&[player, stranger, stranger, stranger]), 1);
        assert_eq!(evicted(&[player, other, stranger, other]), 1);
        // With one connection each, the oldest goes.
        assert_eq!(evicted(&[player, stranger, other]), 0);
    }
}
