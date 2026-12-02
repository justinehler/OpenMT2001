//! Existing available audio consumers extracted from exact public Intro.
//! Simulation inputs arrive through nonblocking drains. City audio uses the
//! current pose published before Sample; city and music service once per draw.
use super::super::Inspection;
use openmt2001::stall::SenderExt;
use std::time::Instant;

/// Draw-owned audio service. Request drains also poll decoding, but only this
/// once-per-draw entry advances the outgoing music level.
pub(crate) fn service_frame(view: &mut Inspection, allow_music_poll: bool) -> Result<(), String> {
    service_with_music_poll(view, allow_music_poll)?;
    // The live endpoint publishes its raw current pose before interpolation.
    // Rendering's interpolated CameraSample must not replace that listener.
    if view.camera_endpoint.is_none() {
        let (eye, target) = legacy_listener(view);
        view.transport_audio_player.set_listener(eye, target);
    }
    let camera = view.transport_audio_player.listener_position();
    view.transport_audio_player.service_frame(camera);
    if music_admitted(view, allow_music_poll)
        && let Err(error) = view.era_audio_player.service()
    {
        eprintln!("Era music unavailable: {error}");
    }
    Ok(())
}
/// Raw script/follow modes use the one camera owner; ordinary legacy block
/// and building callbacks keep their current eased triples in the inertia.
fn legacy_listener(view: &Inspection) -> ([f32; 3], [f32; 3]) {
    if let Some(producer) = &view.camera_producer {
        if producer.raw_camera_enabled(view.strategic)
            || !producer.legacy_callback_enabled(view.strategic)
            || view.citizen.active.is_some()
            || matches!(producer.kind(), 9 | 10 | 16)
        {
            return producer.current_camera();
        }
        return view.inertia.current();
    }
    if view.camera_ui.is_none() && !view.strategic {
        view.inertia.current()
    } else {
        (view.camera.eye, view.camera.target)
    }
}
fn music_admitted(view: &Inspection, allow_music_poll: bool) -> bool {
    allow_music_poll
        && view
            .music_admission
            .as_ref()
            .is_none_or(|gate| gate.permits_attachment())
}

pub fn service_available(view: &mut Inspection) -> Result<(), String> {
    service_with_music_poll(view, true)
}
pub(crate) fn service_with_music_poll(
    view: &mut Inspection,
    allow_music_poll: bool,
) -> Result<(), String> {
    let _stage = openmt2001::stall_stage!("UI audio request service");
    while !view.auction_audio_player.output_pending()
        && let Some(request) = view
            .auction_audio_requests
            .as_ref()
            .and_then(|receiver| receiver.try_recv().ok())
    {
        let _ = request.reply.stall_send(
            view.auction_audio_player.apply(request.operation),
            openmt2001::stall_site!("channel send"),
        );
    }
    // 465516 switches to mode 1 once the prepared auction room is active.
    let auction_active = view
        .auction
        .scene
        .as_ref()
        .is_some_and(|(_, active)| *active);
    view.transport_audio_player
        .set_interface_mode(transport_interface_mode(auction_active, view.strategic));
    view.transport_audio_player
        .drain_requests(view.transport_audio_requests.as_ref());
    while !view.era_audio_player.output_pending()
        && let Some(request) = view
            .era_audio_requests
            .as_ref()
            .and_then(|receiver| receiver.try_recv().ok())
    {
        let _ = request.reply.stall_send(
            view.era_audio_player.apply(request.operation),
            openmt2001::stall_site!("channel send"),
        );
    }
    let admitted = music_admitted(view, allow_music_poll);
    if admitted && let Err(error) = view.era_audio_player.poll() {
        eprintln!("Era music unavailable: {error}");
    }
    while !view.gameplay_sound_player.output_pending()
        && let Some(request) = view
            .gameplay_sound_requests
            .as_ref()
            .and_then(|receiver| receiver.try_recv().ok())
    {
        if matches!(
            request.operation,
            crate::gameplay_sound::Operation::Ledger { .. }
        ) {
            view.last_status_query = Instant::now() - std::time::Duration::from_secs(1);
        }
        let result = if request.operation == crate::gameplay_sound::Operation::AuctionAmbientCreate
        {
            view.gameplay_sound_player
                .enter_auction(&mut view.transport_audio_player)
        } else {
            view.gameplay_sound_player.apply(request.operation)
        };
        if request
            .reply
            .stall_send(result.clone(), openmt2001::stall_site!("channel send"))
            .is_err()
            && let Err(error) = result
        {
            eprintln!("Script sound unavailable: {error}");
        }
    }
    Ok(())
}

fn transport_interface_mode(auction_active: bool, strategic: bool) -> u32 {
    if auction_active {
        1
    } else if strategic {
        3
    } else {
        0
    }
}

#[cfg(test)]
#[path = "audio_transport_tests.rs"]
mod transport_tests;
