//! Nonblocking worker queues bounded by retained object and payload bytes.
use super::{Command, network};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
    mpsc::{self, TryRecvError, TrySendError},
};

pub(super) trait Retained {
    fn retained_bytes(&self) -> usize;
}
fn message_heap(message: &network::Message) -> usize {
    use network::Message;
    match message {
        Message::CommandRequest(request) | Message::CommandDropped(request) => {
            request.payload.capacity()
        }
        Message::CommandCommit(commit) => commit.request.payload.capacity(),
        // Worker queues carry only command, barrier and sample messages. Charge
        // a full encoded frame for other variants used by local test helpers.
        Message::CommandDeadline { .. }
        | Message::CommandRejected { .. }
        | Message::PlayerMessage(_)
        | Message::Barrier { .. }
        | Message::StateSample(_) => 0,
        _ => network::codec::MAX_FRAME,
    }
}
impl Retained for Command {
    fn retained_bytes(&self) -> usize {
        size_of::<Self>()
            + match self {
                Self::Gameplay(_, _, message) | Self::GameplayPeer(_, _, message) => {
                    size_of::<network::Message>() + message_heap(message)
                }
                Self::Snapshot(_, payload) => {
                    size_of::<(
                        network::Connection,
                        network::snapshot_transfer::SnapshotHeader,
                        Vec<u8>,
                    )>() + payload.2.capacity()
                }
                _ => 0,
            }
    }
}
impl Retained for network::commands::Gameplay {
    fn retained_bytes(&self) -> usize {
        size_of::<Self>()
            + match self {
                Self::Frame(frame) => {
                    size_of::<network::commands::Ingress>() + message_heap(&frame.message)
                }
                Self::Adopted { commit, .. } => commit.request.payload.capacity(),
                _ => 0,
            }
    }
}
impl Retained for network::synchronization::Ingress {
    fn retained_bytes(&self) -> usize {
        size_of::<Self>() + message_heap(&self.message)
    }
}

pub(super) struct Sender<T> {
    sender: mpsc::Sender<(T, usize)>,
    queued: Arc<AtomicUsize>,
    capacity: usize,
}
pub(super) struct Receiver<T> {
    receiver: mpsc::Receiver<(T, usize)>,
    queued: Arc<AtomicUsize>,
}
pub(super) fn channel<T>(capacity: usize) -> (Sender<T>, Receiver<T>) {
    let (sender, receiver) = mpsc::channel();
    let queued = Arc::new(AtomicUsize::new(0));
    (
        Sender {
            sender,
            queued: queued.clone(),
            capacity,
        },
        Receiver { receiver, queued },
    )
}
impl<T: Retained> Sender<T> {
    #[cfg(test)]
    pub fn set_capacity(&mut self, capacity: usize) -> usize {
        std::mem::replace(&mut self.capacity, capacity)
    }
    pub fn send(&self, value: T) -> Result<(), TrySendError<T>> {
        // Include channel bookkeeping and allocation overhead per item. Reserve
        // before publication, since the consumer can receive immediately.
        let bytes = value.retained_bytes().saturating_add(64);
        if self
            .queued
            .try_update(Ordering::AcqRel, Ordering::Acquire, |queued| {
                queued
                    .checked_add(bytes)
                    .filter(|total| *total <= self.capacity)
            })
            .is_err()
        {
            return Err(TrySendError::Full(value));
        }
        if let Err(mpsc::SendError((value, _))) = self.sender.send((value, bytes)) {
            self.queued.fetch_sub(bytes, Ordering::AcqRel);
            return Err(TrySendError::Disconnected(value));
        }
        Ok(())
    }
}
impl<T> Receiver<T> {
    pub fn try_recv(&self) -> Result<T, TryRecvError> {
        let (value, bytes) = self.receiver.try_recv()?;
        self.queued.fetch_sub(bytes, Ordering::AcqRel);
        Ok(value)
    }
    pub fn try_iter(&self) -> impl Iterator<Item = T> + '_ {
        std::iter::from_fn(|| self.try_recv().ok())
    }
    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.queued.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Debug, PartialEq)]
    struct Payload(Vec<u8>);
    impl Retained for Payload {
        fn retained_bytes(&self) -> usize {
            size_of::<Self>() + self.0.capacity()
        }
    }
    #[test]
    fn byte_limit_releases_exactly_the_consumed_reservation() {
        let cost = size_of::<Payload>() + 64;
        let (sender, receiver) = channel(cost * 2 + 100);
        sender.send(Payload(vec![1; 100])).unwrap();
        sender.send(Payload(vec![])).unwrap();
        assert_eq!(receiver.bytes(), cost * 2 + 100);
        assert_eq!(
            sender.send(Payload(vec![])),
            Err(TrySendError::Full(Payload(vec![])))
        );
        assert_eq!(receiver.try_recv(), Ok(Payload(vec![1; 100])));
        assert_eq!(receiver.bytes(), cost);
        sender.send(Payload(vec![2; 100])).unwrap();
        assert_eq!(receiver.try_recv(), Ok(Payload(vec![])));
        assert_eq!(receiver.try_recv(), Ok(Payload(vec![2; 100])));
        assert_eq!(receiver.bytes(), 0);
        drop(receiver);
        assert_eq!(
            sender.send(Payload(vec![])),
            Err(TrySendError::Disconnected(Payload(vec![])))
        );
    }
}
