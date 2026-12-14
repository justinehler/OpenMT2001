//! CPU tests of the production owner/prefix and physical admission. Output
//! mixers are retained but never attached to an OS audio device.
use super::*;
use winit::keyboard::{KeyCode, PhysicalKey};
fn owner() -> Owner {
    let (process, receipt) = crate::live_host::process_runtime::test_frontend_startup();
    ProcessFrontend::new(
        receipt,
        process,
        WindowId::from(7),
        crate::settings_menu::Levels {
            music: 63,
            effects: 83,
        },
    )
    .unwrap()
}
#[test]
fn ordinary_birth_and_menu_focus_preserve_native_cells_and_saved_audio() {
    let owner = owner();
    let mut p = owner.borrow_mut();
    assert!(
        p.activation.guards().active
            && p.activation.guards().sound_enabled
            && p.activation.guards().music_enabled
    );
    assert!(p.activation.birth().is_err());
    let cells = p.input.cells().clone();
    let characters = p.input.characters().clone();
    p.observe(true).unwrap(); // Wrapper suspended0: no unconditional Resume.
    assert_eq!(
        (p.audio.music_level(), p.audio.factor()),
        (63, crate::music_gain::normalized_percentage(83))
    );
    p.observe(false).unwrap();
    assert_eq!(p.wrapper.suspended_byte(), 1);
    assert!(p.audio.music_paused());
    assert_eq!(p.audio.music_level(), 0);
    let mut expected = cells.clone();
    expected.input_enabled = 0;
    expected.focus_transition = 1; // preceding actual Gain writes1; Loss retains it.
    assert_eq!(p.input.cells().focus_transition, 1);
    assert_eq!(p.input.cells(), &expected);
    assert_eq!(p.input.characters(), &characters);
    p.commit_levels(crate::settings_menu::Levels {
        music: 25,
        effects: 25,
    });
    assert!(p.audio.music_paused());
    p.observe(true).unwrap();
    assert_eq!(p.wrapper.suspended_byte(), 0);
    assert_eq!(p.audio.music_level(), 63);
    assert_eq!(
        p.audio.factor(),
        crate::music_gain::normalized_percentage(83)
    );
    expected.input_enabled = 1;
    expected.focus_transition = 1;
    assert_eq!(p.input.cells(), &expected);
    assert_eq!(p.input.characters(), &characters);
    assert_eq!(p.custody.as_ref().unwrap().tasks.len(), 4);
    assert_eq!(
        p.custody.as_ref().unwrap().pause.bytes[0],
        1,
        "startup hold survives focus"
    );
}
#[test]
fn menu_signed_reason3_uses_same_wrapper_and_all_nine_bytes() {
    for reason in [-128i8, -1, 0, 1, 2, 127] {
        let owner = owner();
        let mut p = owner.borrow_mut();
        p.custody.as_mut().unwrap().pause.bytes = [0, 0, 0, reason as u8, 0, 0xa5, 0x5a, 0x92, 0];
        p.observe(false).unwrap();
        p.observe(true).unwrap();
        assert_eq!(p.wrapper.suspended_byte(), u8::from(reason > 0));
        assert_eq!(p.custody.as_ref().unwrap().pause.bytes[3], reason as u8);
        assert_eq!(
            &p.custody.as_ref().unwrap().pause.bytes[5..8],
            &[0xa5, 0x5a, 0x92]
        );
    }
}
#[test]
fn actual_receiver_reread_reports_partial_mouse_prefix_without_retained_stores() {
    for replace in [false, true] {
        let owner = owner();
        let mut p = owner.borrow_mut();
        let cells = p.input.cells().clone();
        let receiver = p.receiver.as_ref().unwrap().clone();
        p.after_mouse = Some(Box::new(move |p| {
            p.receiver = replace.then(|| {
                Rc::new(RefCell::new(Receiver {
                    identity: 2,
                    window: WindowId::from(7),
                    admitted: [false; 2],
                }))
            });
        }));
        assert!(p.observe(true).is_err());
        assert_eq!(receiver.borrow().admitted, [true, false]);
        assert_eq!(p.input.cells(), &cells);
        assert_eq!(p.wrapper.suspended_byte(), 0);
        assert_eq!(p.phase, Phase::Failed);
        assert!(p.take_custody(true).is_err());
    }
}
#[test]
fn physical_suffix_preserves_fences_and_foreground_admission_and_cancels_overflow() {
    let owner = owner();
    let mut p = owner.borrow_mut();
    let window = WindowId::from(7);
    p.observe(true).unwrap();
    let key = PhysicalSample::Key {
        key: PhysicalKey::Code(KeyCode::ArrowRight),
        down: true,
        repeat: false,
    };
    assert!(p.sample(WindowId::from(8), key, 0, 0).is_err());
    p.sample(window, key, 1, 0).unwrap();
    assert!(p.take_samples().is_empty());
    p.complete_physical(1);
    assert!(matches!(
        &p.take_samples()[..],
        [PhysicalSample::Key { down: true, .. }]
    ));
    p.sample(window, key, 2, 1).unwrap();
    p.observe(false).unwrap();
    p.complete_physical(2);
    assert!(
        p.take_samples().is_empty(),
        "loss admission rejects the physical suffix"
    );
    for _ in 0..256 {
        p.sample(window, key, 3, 2).unwrap();
    }
    // One more than the suffix holds cancels it and releases everything held,
    // and the session lives on.
    p.sample(window, key, 3, 2).unwrap();
    assert_ne!(p.phase, Phase::Failed);
    assert_eq!(p.cancelled_samples, 257);
    assert!(matches!(&p.take_samples()[..], [PhysicalSample::Unfocus]));
    p.complete_physical(3);
    assert!(p.take_samples().is_empty(), "the cancelled suffix is gone");
    p.sample(window, key, 4, 3).unwrap();
    assert_eq!(p.physical.len(), 1, "later input queues normally");
}
#[test]
fn move_only_cut_loading_and_join_return_reconcile_only_newest_observation() {
    let owner = owner();
    let mut p = owner.borrow_mut();
    p.observe(false).unwrap();
    let input = p.input.cells().clone();
    let audio = p.audio.clone();
    let mut custody = p.take_custody(true).unwrap();
    custody.pause.bytes = [0, 3, 4, 5, 6, 0x12, 0x34, 0x56, 1];
    custody.tasks[0][1..4].copy_from_slice(&[0xa1, 0xb2, 0xc3]);
    let tasks = custody.tasks.clone();
    p.observe(true).unwrap();
    p.observe(false).unwrap();
    p.observe(true).unwrap();
    assert_eq!(
        p.input.cells(),
        &input,
        "Loading only caches OS observation"
    );
    p.return_custody(custody).unwrap();
    assert!(audio.same_owner(&p.audio));
    assert_eq!(
        &p.custody.as_ref().unwrap().pause.bytes[1..],
        &[3, 4, 5, 5, 0x12, 0x34, 0x56, 1]
    );
    assert_eq!(p.custody.as_ref().unwrap().tasks, tasks);
    assert_eq!(p.input.cells().input_enabled, 1);
    assert_eq!(
        p.wrapper.suspended_byte(),
        1,
        "positive real reason3 prevents Resume"
    );
    let custody = p.take_custody(false).unwrap();
    let observed = p.observation;
    p.return_custody(custody).unwrap();
    assert_eq!(p.observation, observed);
    assert_eq!(
        p.custody.as_ref().unwrap().pause.bytes[4],
        5,
        "no extra return operation when focus unchanged"
    );
}
#[test]
fn new_menu_pcm_runs_at_current_level_and_old_generation_never_appends() {
    let owner = owner();
    let mut p = owner.borrow_mut();
    p.observe(true).unwrap();
    let token = p.menu_token().unwrap();
    p.observe(false).unwrap();
    p.commit_levels(crate::settings_menu::Levels {
        music: 25,
        effects: 25,
    });
    let (mixer, mut source) = rodio::mixer::mixer(2, 44100);
    p.attach_menu(&mixer, token.clone(), vec![1.; 64]).unwrap();
    assert!(!p.menu_music.as_ref().unwrap().is_paused());
    assert_eq!(
        p.menu_music.as_ref().unwrap().volume(),
        crate::music_gain::amplitude(25)
    );
    assert!(source.by_ref().take(4096).any(|sample| sample > 0.));
    p.stop_menu().unwrap();
    assert!(!token.is_current());
    assert!(p.attach_menu(&mixer, token, vec![1.; 64]).is_err());
    p.observe(true).unwrap();
    assert!(p.menu_music.is_none());
}
#[test]
fn dispatch_fresh_reset_preserves_padding_frequency_and_timer_envelope() {
    let mut custody = DispatchCustody::startup(openmt2001::pause::State { bytes: [0; 9] }).unwrap();
    custody.pause.bytes = [2, 0, 0, 3, 4, 5, 6, 7, 1];
    custody.frequency.frequency = 17.;
    custody.frequency.calendar_timer = Some(1);
    custody.frequency.logic_timer = Some(2);
    custody.frame.statistics_since = 999;
    custody.frame.rate = 23.;
    custody.frame.frames = 7;
    custody.frame.pending_seconds = 0.125;
    custody.frame.pending_groups = 0xa7;
    for task in &mut custody.tasks {
        task[1..4].copy_from_slice(&[3, 4, 5]);
        task[12..16].copy_from_slice(&99f32.to_le_bytes());
    }
    let (mut seed, mut timing) = custody.prepare_start(true).unwrap();
    seed.fresh_reset().unwrap();
    assert_eq!(seed.pause.bytes, [0, 0, 0, 3, 4, 5, 6, 7, 1]);
    assert_eq!(
        (
            seed.frequency.frequency,
            seed.frequency.calendar_timer,
            seed.frequency.logic_timer
        ),
        (17., Some(1), Some(2))
    );
    for task in seed.tasks {
        assert_eq!(&task[1..4], &[3, 4, 5]);
        assert_eq!(&task[12..16], &0f32.to_le_bytes());
    }
    timing.frame.synchronize(123);
    assert_eq!(
        (
            timing.frame.previous,
            timing.frame.current,
            timing.frame.statistics_since,
            timing.frame.rate,
            timing.frame.frames,
            timing.frame.pending_seconds,
            timing.frame.pending_groups
        ),
        (123, 123, 999, 23., 7, 0.125, 0xa7)
    );
}

#[test]
fn first_admitted_resume_uses_constructor_saved_defaults_independent_of_preferences() {
    let owner = owner();
    let mut p = owner.borrow_mut();
    p.wrapper = native::Frontend::from_process_byte(1);
    p.observe(true).unwrap();
    assert_eq!((p.audio.factor(), p.audio.music_level()), (1., 75));
    assert_eq!(p.wrapper.suspended_byte(), 0);
}

#[test]
fn gain_down_loss_before_receipt_never_reestablishes_app_camera_or_desktop_holds() {
    use crate::intro::{FreshRequest, focus};
    let owner = owner();
    owner.borrow_mut().observe(true).unwrap();
    let custody = owner.borrow_mut().take_custody(false).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut route = focus::Route::default();
    route.install(Box::new(Provider(owner.clone()))).unwrap();
    route.observe(true).unwrap();
    route.attach(tx).unwrap();
    owner.borrow_mut().note_sent(route.sent());
    let window = WindowId::from(7);
    for sample in [
        PhysicalSample::Key {
            key: PhysicalKey::Code(KeyCode::ArrowRight),
            down: true,
            repeat: false,
        },
        PhysicalSample::Key {
            key: PhysicalKey::Code(KeyCode::Enter),
            down: true,
            repeat: false,
        },
        PhysicalSample::Button {
            button: MouseButton::Right,
            down: true,
        },
        PhysicalSample::Button {
            button: MouseButton::Left,
            down: true,
        },
    ] {
        owner
            .borrow_mut()
            .sample(window, sample, route.sent(), route.completed())
            .unwrap();
    }
    owner.borrow_mut().observe(false).unwrap();
    route.observe(false).unwrap();
    owner.borrow_mut().note_sent(route.sent());
    owner
        .borrow_mut()
        .sample(
            window,
            PhysicalSample::Unfocus,
            route.sent(),
            route.completed(),
        )
        .unwrap();
    let mut camera = super::super::camera_live::PhysicalInput::default();
    let mut desktop = crate::menu::desktop_quit::Keys::default();
    let mut left = crate::app::ParticipantLeft::default();
    let consume = |samples: Vec<PhysicalSample>,
                   camera: &mut super::super::camera_live::PhysicalInput,
                   desktop: &mut crate::menu::desktop_quit::Keys,
                   left: &mut crate::app::ParticipantLeft| {
        for sample in samples {
            project_camera_sample(camera, None, sample).unwrap();
            crate::app::apply_desktop_sample(desktop, left, sample);
        }
    };
    consume(
        owner.borrow_mut().take_samples(),
        &mut camera,
        &mut desktop,
        &mut left,
    );
    let mut pause = custody.pause;
    let mut tasks = custody.tasks;
    // Real broker/Host prefix receipts arrive only AFTER loss cleanup ran.
    for _ in 0..2 {
        let event = match rx.recv().unwrap() {
            FreshRequest::Focus(event) => event,
            _ => panic!("focus FIFO"),
        };
        let worker = std::thread::spawn(move || {
            let mut host = crate::live_host::Host::new([0.; 3]);
            event.apply(&mut host, &mut pause, &mut tasks).unwrap();
            (pause, tasks)
        });
        route.wait_prefix();
        route.service_one().unwrap();
        (pause, tasks) = worker.join().unwrap();
        route.poll().unwrap();
        owner.borrow_mut().complete_physical(route.completed());
        consume(
            owner.borrow_mut().take_samples(),
            &mut camera,
            &mut desktop,
            &mut left,
        );
        let (keys, buttons, delta) = camera.snapshot().unwrap();
        assert_eq!(keys, [false; 4]);
        assert_eq!(buttons, [false; 2]);
        assert_eq!(delta, [0; 2]);
        assert!(!desktop.right());
    }
    assert_eq!(owner.borrow().cancelled_samples, 4);
    assert!(
        crate::app::apply_desktop_sample(
            &mut desktop,
            &mut left,
            PhysicalSample::Button {
                button: MouseButton::Left,
                down: true
            }
        ),
        "left history was cleaned before any later press"
    );
    route.detach();
}
#[test]
fn relative_motion_waits_for_foreground_and_never_fills_the_physical_suffix() {
    let owner = owner();
    let mut p = owner.borrow_mut();
    let window = WindowId::from(7);
    let motion = PhysicalSample::Motion([3., -2.]);
    p.observe(true).unwrap();
    // A pending focus receipt drops motion instead of queueing it, so a fast
    // mouse cannot overflow the suffix while the mouse is being acquired.
    for _ in 0..1000 {
        p.sample(window, motion, 1, 0).unwrap();
    }
    assert_ne!(p.phase, Phase::Failed);
    p.complete_physical(1);
    assert!(p.take_samples().is_empty());
    p.sample(window, motion, 1, 1).unwrap();
    assert!(matches!(
        &p.take_samples()[..],
        [PhysicalSample::Motion([3., -2.])]
    ));
    p.observe(false).unwrap();
    p.sample(window, motion, 1, 1).unwrap();
    assert!(
        p.take_samples().is_empty(),
        "a background window gets no camera motion"
    );
}

#[test]
fn effects_only_preferences_do_not_touch_music_member_or_focus_restore_cells() {
    let owner = owner();
    let mut p = owner.borrow_mut();
    let music_owner = audio::MusicOwner::new();
    let (mixer, _output) = rodio::mixer::mixer(2, 44100);
    let music = p
        .audio
        .music_sink(&mixer, music_owner.token().unwrap())
        .unwrap();
    music.set_source_level(40);
    p.commit_levels(crate::settings_menu::Levels {
        music: 63,
        effects: 25,
    });
    assert_eq!(music.source_level(), 40);
    p.restore_levels(crate::settings_menu::Levels {
        music: 63,
        effects: 25,
    });
    assert_eq!(music.source_level(), 63);
    p.observe(false).unwrap();
    p.commit_levels(crate::settings_menu::Levels {
        music: 63,
        effects: 50,
    });
    assert_eq!(music.source_level(), 0);
    p.observe(true).unwrap();
    assert_eq!(music.source_level(), 63);
    assert_eq!(
        p.audio.factor(),
        crate::music_gain::normalized_percentage(25)
    );
}

/// Replays admitted samples through the real camera, desktop and left-button
/// histories, as `App::drain_physical` does.
struct Histories {
    camera: super::super::camera_live::PhysicalInput,
    desktop: crate::menu::desktop_quit::Keys,
    left: crate::app::ParticipantLeft,
}
impl Histories {
    fn new() -> Self {
        Self {
            camera: Default::default(),
            desktop: Default::default(),
            left: Default::default(),
        }
    }
    fn consume(&mut self, p: &mut ProcessFrontend) {
        for sample in p.take_samples() {
            project_camera_sample(&mut self.camera, None, sample).unwrap();
            crate::app::apply_desktop_sample(&mut self.desktop, &mut self.left, sample);
        }
    }
    /// After the camera's next 50 Hz tick has taken every quick tap, nothing
    /// is held: a tap shorter than a tick still counts until then.
    fn assert_nothing_held(&mut self) {
        self.camera.consumed();
        assert_eq!(
            self.camera.snapshot().unwrap(),
            ([false; 4], [false; 2], [0; 2])
        );
        assert_eq!(self.camera.district_keys(), [false; 4]);
        assert!(!self.desktop.right());
    }
}
fn arrow(down: bool) -> PhysicalSample {
    PhysicalSample::Key {
        key: PhysicalKey::Code(KeyCode::ArrowRight),
        down,
        repeat: false,
    }
}

#[test]
fn pointer_flood_while_focus_is_pending_neither_queues_nor_fails_the_session() {
    let owner = owner();
    let mut p = owner.borrow_mut();
    let window = WindowId::from(7);
    p.observe(true).unwrap();
    p.phase = Phase::World;
    // Mouse movement during a pending focus or pause receipt, with the suffix
    // already full of real input, must not end the session.
    for _ in 0..10_000 {
        p.sample(window, PhysicalSample::Pointer, 1, 0).unwrap();
    }
    assert_ne!(p.phase, Phase::Failed);
    assert!(p.physical.is_empty());
    assert!(p.take_samples().is_empty());
    p.complete_physical(1);
    assert!(p.take_samples().is_empty());
    // A settled focus never queues the pointer either.
    p.sample(window, PhysicalSample::Pointer, 1, 1).unwrap();
    assert!(p.take_samples().is_empty());
    assert!(
        p.sample(WindowId::from(8), PhysicalSample::Pointer, 1, 1)
            .is_err()
    );
}

#[test]
fn typing_past_the_suffix_during_a_pending_receipt_releases_input_instead_of_failing() {
    let owner = owner();
    let mut p = owner.borrow_mut();
    let window = WindowId::from(7);
    p.observe(true).unwrap();
    p.phase = Phase::World;
    let mut held = Histories::new();
    // ArrowRight is already down when the receipt goes pending, and its release
    // is among the input the overflow throws away.
    p.sample(window, arrow(true), 0, 0).unwrap();
    held.consume(&mut p);
    assert_eq!(
        held.camera.snapshot().unwrap().0,
        [true, false, false, false]
    );
    p.sample(window, arrow(false), 1, 0).unwrap();
    for _ in 0..300 {
        p.sample(window, arrow(true), 1, 0).unwrap();
        p.sample(window, arrow(false), 1, 0).unwrap();
    }
    assert_ne!(p.phase, Phase::Failed);
    assert!(p.physical.len() <= MAX_PHYSICAL_SUFFIX);
    p.complete_physical(1);
    held.consume(&mut p);
    held.assert_nothing_held();
    // The session keeps taking input afterwards.
    p.sample(window, arrow(true), 1, 1).unwrap();
    held.consume(&mut p);
    assert_eq!(
        held.camera.snapshot().unwrap().0,
        [true, false, false, false]
    );
}

#[test]
fn releases_during_loading_and_draining_reach_the_histories_their_presses_began() {
    let owner = owner();
    let mut p = owner.borrow_mut();
    let window = WindowId::from(7);
    p.observe(true).unwrap();
    let mut held = Histories::new();
    let right = PhysicalSample::Button {
        button: MouseButton::Right,
        down: true,
    };
    for sample in [arrow(true), right] {
        p.sample(window, sample, 0, 0).unwrap();
    }
    held.consume(&mut p);
    assert_eq!(
        held.camera.snapshot().unwrap().0,
        [true, false, false, false]
    );
    assert!(held.desktop.right());
    // Loading starts the world; the keys come up while it loads.
    let custody = p.take_custody(false).unwrap();
    assert_eq!(p.phase, Phase::Loading);
    // A press that arrives during the cut belongs to no one and is dropped;
    // the releases still reach the histories.
    p.sample(window, arrow(true), 0, 0).unwrap();
    assert_eq!(
        p.cancelled_samples, 1,
        "only the press during the cut is dropped"
    );
    held.consume(&mut p);
    p.sample(window, arrow(false), 0, 0).unwrap();
    p.sample(
        window,
        PhysicalSample::Button {
            button: MouseButton::Right,
            down: false,
        },
        0,
        0,
    )
    .unwrap();
    held.consume(&mut p);
    held.assert_nothing_held();
    // Leaving the world is the same: a hold begun in the world and ended while
    // it drains does not survive into the menu.
    p.return_custody(custody).unwrap();
    p.phase = Phase::World;
    p.sample(window, arrow(true), 0, 0).unwrap();
    held.consume(&mut p);
    assert_eq!(
        held.camera.snapshot().unwrap().0,
        [true, false, false, false]
    );
    p.draining();
    assert_eq!(p.phase, Phase::Draining);
    p.sample(window, arrow(false), 0, 0).unwrap();
    held.consume(&mut p);
    held.assert_nothing_held();
}
