//! Bounded worker ingress with enough headroom to admit one complete TCP pass.
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
    mpsc::{self, TryRecvError, TrySendError},
};

pub(super) struct Sender<T> {
    sender: mpsc::SyncSender<T>,
    queued: Arc<AtomicUsize>,
    capacity: usize,
}
pub(super) struct Receiver<T> {
    receiver: mpsc::Receiver<T>,
    queued: Arc<AtomicUsize>,
}
pub(super) fn channel<T>(capacity: usize) -> (Sender<T>, Receiver<T>) {
    let (sender, receiver) = mpsc::sync_channel(capacity);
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
impl<T> Sender<T> {
    pub fn remaining(&self) -> usize {
        self.capacity
            .saturating_sub(self.queued.load(Ordering::Acquire))
    }
    pub fn send(&self, value: T) -> Result<(), TrySendError<T>> {
        // Count before publication: the consumer can receive immediately.
        self.queued.fetch_add(1, Ordering::AcqRel);
        if let Err(error) = self.sender.try_send(value) {
            self.queued.fetch_sub(1, Ordering::AcqRel);
            return Err(error);
        }
        Ok(())
    }
}
impl<T> Receiver<T> {
    pub fn try_recv(&self) -> Result<T, TryRecvError> {
        let value = self.receiver.try_recv()?;
        self.queued.fetch_sub(1, Ordering::AcqRel);
        Ok(value)
    }
    pub fn try_iter(&self) -> impl Iterator<Item = T> + '_ {
        std::iter::from_fn(|| self.try_recv().ok())
    }
    pub fn len(&self) -> usize {
        self.queued.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wire_robustness_ingress_backpressure_preserves_fifo_and_capacity() {
        let (sender, receiver) = channel(16);
        for start in 0..128 {
            for value in start..start + 16 {
                sender.send(value).unwrap();
            }
            assert_eq!(sender.remaining(), 0);
            assert_eq!(sender.send(999), Err(TrySendError::Full(999)));
            assert_eq!(sender.remaining(), 0);
            for value in start..start + 16 {
                assert_eq!(receiver.try_recv(), Ok(value));
            }
            assert_eq!(sender.remaining(), 16);
        }
        drop(receiver);
        assert_eq!(sender.send(999), Err(TrySendError::Disconnected(999)));
        assert_eq!(sender.remaining(), 16);
    }
}
