//! Invented tracks and Lua hubs, through startup/attract's camera-service entry.
use super::*;
use openmt2001::flyby_script::Retained;

fn track(samples: usize, offset: f32) -> Vec<u8> {
    let frames = samples + 1;
    let mut bytes = vec![0; 16 + frames * 48 + 52];
    for (at, value) in [(0, 0x10000u32), (4, 0x47)] {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    for (at, value) in [(8, 4u16), (10, 1), (12, frames as u16)] {
        bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }
    for frame in 1..frames {
        for (vertex, point) in [[10., 0., 4.], [30., 11., 9.], [30., 10., 9.], [0.; 3]]
            .into_iter()
            .enumerate()
        {
            for (axis, value) in point.into_iter().enumerate() {
                let at = 16 + frame * 48 + vertex * 12 + axis * 4;
                bytes[at..at + 4].copy_from_slice(&(value + offset + frame as f32).to_le_bytes());
            }
        }
    }
    let end = 16 + frames * 48;
    bytes[end + 38..end + 40].copy_from_slice(&6u16.to_le_bytes());
    for (index, vertex) in [2u16, 0, 1, 1, 3, 2].into_iter().enumerate() {
        let at = end + 40 + index * 2;
        bytes[at..at + 2].copy_from_slice(&vertex.to_le_bytes());
    }
    bytes
}

fn hub(handler: &str) -> Vec<u8> {
    format!(
        r#"
        function EVENT_Level()
            Calendar.hour=13
            Camera.SetFlybyMode("gamedata/cut_scenes/first.tm")
        end
        wraps=0
        {handler}
    "#
    )
    .into_bytes()
}

#[test]
fn no_logo_wrap_keeps_running_with_or_without_a_retained_handler() {
    for handler in [
        "",
        r#"function CATCHEVENT_FlybyEnded(a)
        wraps=wraps+1; Calendar.hour=wraps+4; return 0
    end"#,
    ] {
        let (selection, script) = Retained::start(hub(handler), None, 71, 2).unwrap();
        let mut logos = selection.logos;
        assert!(!logos);
        let bytes = track(2, 0.);
        let mut playback = Playback::new(&Flyby::parse(&bytes).unwrap()).unwrap();
        let mut opening = Default::default();
        let mut catches = 0;
        let progress = advance_flyby(
            &mut playback,
            &mut logos,
            &mut opening,
            8,
            || {
                catches += 1;
                script.ended(2)
            },
            |_| panic!("this handler does not change tracks"),
        )
        .unwrap();
        assert!(!progress.ended, "track duration must not open the menu");
        assert_eq!(catches, 3, "each wrap dispatches exactly once");
        assert_eq!(progress.hour, (!handler.is_empty()).then_some(7));
        assert_eq!(playback.callbacks(), 9);
        let repeated = advance_flyby(
            &mut playback,
            &mut logos,
            &mut opening,
            8,
            || panic!("a redraw cannot dispatch an old wrap"),
            |_| unreachable!(),
        )
        .unwrap();
        assert!(!repeated.ended);
    }
}

#[test]
fn no_logo_callback_replaces_the_track_without_resetting_service_time() {
    let (selection, script) = Retained::start(
        hub(r#"
        function CATCHEVENT_FlybyEnded(a)
            wraps=wraps+1
            Calendar.hour=wraps+6
            Camera.SetFlybyMode("gamedata/cut_scenes/next.tm")
        end
    "#),
        None,
        83,
        2,
    )
    .unwrap();
    let mut logos = selection.logos;
    let bytes = track(2, 0.);
    let mut playback = Playback::new(&Flyby::parse(&bytes).unwrap()).unwrap();
    let mut opening = Default::default();
    let mut loads = 0;
    let progress = advance_flyby(
        &mut playback,
        &mut logos,
        &mut opening,
        6,
        || script.ended(2),
        |name| {
            assert_eq!(name, "next.tm");
            loads += 1;
            Ok(track(3, 5.))
        },
    )
    .unwrap();
    assert!(!progress.ended);
    assert_eq!(loads, 2, "new route wraps after its own four frames");
    assert_eq!(progress.hour, Some(8));
    assert_eq!(
        playback.callbacks(),
        7,
        "track replacement preserves delivered service time"
    );
}

#[test]
fn no_logo_callback_can_enable_the_shared_logo_sequence() {
    let (selection, script) = Retained::start(
        hub(r#"
        function CATCHEVENT_FlybyEnded(a) Game.SetLogos(1) end
    "#),
        None,
        97,
        2,
    )
    .unwrap();
    let mut logos = selection.logos;
    let bytes = track(2, 0.);
    let mut playback = Playback::new(&Flyby::parse(&bytes).unwrap()).unwrap();
    let mut opening = Default::default();
    let progress = advance_flyby(
        &mut playback,
        &mut logos,
        &mut opening,
        2,
        || script.ended(2),
        |_| unreachable!(),
    )
    .unwrap();
    assert!(logos, "apply the retained handler's presentation command");
    assert!(!progress.ended);
}
