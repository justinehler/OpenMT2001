use super::*;
use network::commands::Gameplay;

fn until(mut accept: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(15);
    while !accept() {
        assert!(Instant::now() < end, "wire backpressure test timed out");
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn wire_robustness_paused_gameplay_consumer_keeps_bounded_ordered_ingress() {
    let (host, clients) = super::tests::playing_peers(1);
    let client = &clients[0].0;
    let binding = host.bind_world(1).unwrap();
    client.bind_world(2).unwrap();
    const COUNT: u32 = 2300;
    for tick in 26..26 + COUNT {
        host.send_gameplay(binding, None, Message::CommandDeadline { after: 0, tick })
            .unwrap();
    }
    until(|| client.gameplay.len() >= GAMEPLAY_CAPACITY - GAMEPLAY_RESERVE);
    assert!(client.gameplay.len() <= GAMEPLAY_CAPACITY);
    assert_eq!(client.owner.phase(), Ok(network::Phase::Playing));
    let mut received = Vec::new();
    until(|| {
        while let Some(message) = client.poll_gameplay() {
            match message {
                Gameplay::Frame(ingress) => match ingress.message {
                    Message::CommandDeadline { after: 0, tick } => received.push(tick),
                    message => panic!("unexpected message: {message:?}"),
                },
                message => panic!("unexpected gameplay event: {message:?}"),
            }
        }
        assert!(client.failure.lock().unwrap().is_none());
        received.len() == COUNT as usize
    });
    assert_eq!(received, (26..26 + COUNT).collect::<Vec<_>>());
}

#[test]
fn wire_robustness_client_synchronization_flood_backpressures_instead_of_ending_host() {
    let (host, clients) = super::tests::playing_peers(1);
    let (client, slot) = &clients[0];
    host.bind_world(1).unwrap();
    let binding = client.bind_world(2).unwrap();
    const COUNT: usize = 600;
    for index in 0..COUNT {
        client
            .send_synchronization(
                binding,
                None,
                Message::Barrier {
                    sender: *slot,
                    complete: index as u8,
                },
            )
            .unwrap();
    }
    until(|| host.synchronization.len() >= SYNCHRONIZATION_CAPACITY - READ_RESERVE);
    assert!(host.synchronization.len() <= SYNCHRONIZATION_CAPACITY);
    assert_eq!(host.owner.phase(), Ok(network::Phase::Playing));
    let mut received = Vec::new();
    until(|| {
        while let Some(ingress) = host.poll_synchronization() {
            let Message::Barrier { sender, complete } = ingress.message else {
                panic!()
            };
            assert_eq!(sender, *slot);
            received.push(complete);
        }
        assert!(host.failure.lock().unwrap().is_none());
        received.len() == COUNT
    });
    assert_eq!(received, (0..COUNT).map(|n| n as u8).collect::<Vec<_>>());
}
