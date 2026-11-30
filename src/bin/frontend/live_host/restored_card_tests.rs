use super::*;
use openmt2001::session::restore::Presentation;

#[test]
fn restored_card_notices_use_normal_modal_speed_order_and_dismissal() {
    let request = |body| prompt_queue::Request {
        script: None,
        dialog: None,
        title: 1488,
        body,
        dismissal_id: 0,
        card: Some(prompt_queue::CardText {
            affected_body: None,
            portrait: 7,
            actor: [0; 96],
            amount: None,
        }),
    };
    let mut host = Host::new([0.; 3]);
    host.policy.scheduler.iterations = 8;
    host.apply_restored_presentation(vec![
        Presentation::EventCardNotice(Box::new(request(1201))),
        Presentation::EventCardNotice(Box::new(request(1301))),
    ])
    .unwrap();
    assert_eq!(host.policy.scheduler.iterations, 1);
    assert_eq!(host.pending_prompts, [request(1201), request(1301)]);
    host.apply_restored_presentation(vec![]).unwrap();
    let mut queue = prompt_queue::State::default();
    for request in std::mem::take(&mut host.pending_prompts) {
        queue.submit(request);
    }
    assert_eq!(queue.request().unwrap().body, 1201);
    assert!(queue.begin_dismiss().is_none());
    assert_eq!(queue.request().unwrap().body, 1301);
    for _ in 0..1000 {
        assert!(queue.tick().is_none());
    }
    assert!(queue.visible());
    assert!(queue.tick().is_none());
    assert!(!queue.visible());
    assert!(queue.take_dialog_replies().is_empty());
    assert_eq!(
        host.policy.scheduler.iterations, 1,
        "dismissal does not restore speed"
    );
}
