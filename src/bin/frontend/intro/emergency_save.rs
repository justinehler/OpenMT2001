//! One last save of the running game before a fatal stop, through the same
//! durable write as the Save Game panel.
use super::*;
use crate::stop_report::Rescue;
use openmt2001::stall::{ReceiverExt, SenderExt};

/// How long a stopping game waits for its worker to write the save.
const WAIT: std::time::Duration = std::time::Duration::from_secs(8);

/// Ask the game worker for an emergency save and wait for its answer. `request` hands the worker the reply channel; a worker that is gone
/// or silent is reported rather than waited for.
fn ask(
    request: impl FnOnce(mpsc::Sender<Result<PathBuf, String>>) -> bool,
    wait: std::time::Duration,
) -> Rescue {
    let (reply, result) = mpsc::channel();
    if !request(reply) {
        return Rescue::Failed("the game's worker thread had already stopped".into());
    }
    match result.stall_recv_timeout(wait, openmt2001::stall_site!("channel recv_timeout")) {
        Ok(Ok(path)) => Rescue::Saved(path),
        Ok(Err(error)) => Rescue::Failed(error),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            Rescue::Failed("the game did not answer in time".into())
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            Rescue::Failed("the game's worker thread stopped while saving".into())
        }
    }
}

impl Inspection {
    /// Ask this city's worker for the save, waiting at most `wait`.
    pub(super) fn emergency_save(&self, wait: std::time::Duration) -> Rescue {
        let Some(sender) = &self._fresh_session else {
            return Rescue::Failed("this view has no game to save".into());
        };
        ask(
            |reply| {
                sender
                    .stall_send(
                        FreshRequest::EmergencySave {
                            camera: self.camera,
                            game_mode: if self.auction.scene.is_some() { 2 } else { 1 },
                            interface_mode: if self.strategic { 3 } else { 0 },
                            reply,
                        },
                        openmt2001::stall_site!("channel send"),
                    )
                    .is_ok()
            },
            wait,
        )
    }
}
impl Intro {
    /// The emergency save of whatever city is running, or `NoGame`.
    pub(crate) fn emergency_save(&self) -> Rescue {
        self.inspection
            .as_ref()
            .map_or(Rescue::NoGame, |view| view.emergency_save(WAIT))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn city(requests: Option<mpsc::Sender<FreshRequest>>) -> Inspection {
        let mut view = super::super::camera_controls_tests::inspection();
        view._fresh_session = requests;
        view
    }
    /// The running game's worker is gone: reported at once, never a hang.
    #[test]
    fn city_with_a_dead_worker_reports_it() {
        let (sender, requests) = mpsc::channel();
        drop(requests);
        let started = std::time::Instant::now();
        let rescue = city(Some(sender)).emergency_save(Duration::from_secs(30));
        assert!(matches!(&rescue, Rescue::Failed(e) if e.contains("already stopped")));
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(matches!(
            city(None).emergency_save(Duration::from_secs(1)),
            Rescue::Failed(_)
        ));
    }
    /// A live worker gets the emergency-save request; a full disk comes back
    /// as the reason, and a good write as the path.
    #[test]
    fn city_asks_for_an_emergency_save_and_reports_both_outcomes() {
        for answer in [
            Err("Write V2 save: No space left on device".to_string()),
            Ok(PathBuf::from("/saves/Emergency save.sav")),
        ] {
            let (sender, requests) = mpsc::channel();
            let worker = std::thread::spawn({
                let answer = answer.clone();
                move || match requests.recv().unwrap() {
                    FreshRequest::EmergencySave { reply, .. } => reply.send(answer).unwrap(),
                    _ => panic!("expected an emergency save request"),
                }
            });
            let rescue = city(Some(sender)).emergency_save(Duration::from_secs(5));
            worker.join().unwrap();
            match answer {
                Ok(path) => assert_eq!(rescue, Rescue::Saved(path)),
                Err(error) => assert_eq!(rescue, Rescue::Failed(error)),
            }
        }
    }

    /// A worker that saves: its path comes back.
    #[test]
    fn answered_save_is_reported_with_its_path() {
        let rescue = ask(
            |reply| {
                reply.send(Ok("/saves/Emergency save.sav".into())).unwrap();
                true
            },
            Duration::from_secs(1),
        );
        assert_eq!(rescue, Rescue::Saved("/saves/Emergency save.sav".into()));
    }
    /// A save the worker refuses (full disk) is reported with its reason.
    #[test]
    fn refused_save_keeps_the_reason() {
        let rescue = ask(
            |reply| {
                reply
                    .send(Err("Write V2 save: No space left on device".into()))
                    .unwrap();
                true
            },
            Duration::from_secs(1),
        );
        assert_eq!(
            rescue,
            Rescue::Failed("Write V2 save: No space left on device".into())
        );
    }
    /// A dead worker (request channel gone) is reported, not waited for.
    #[test]
    fn dead_worker_is_reported_at_once() {
        let started = std::time::Instant::now();
        let rescue = ask(|_| false, Duration::from_secs(30));
        assert!(matches!(&rescue, Rescue::Failed(e) if e.contains("already stopped")));
        assert!(started.elapsed() < Duration::from_secs(5));
    }
    /// A worker that takes the request and dies before answering.
    #[test]
    fn worker_that_dies_mid_save_is_reported() {
        let rescue = ask(
            |reply| {
                drop(reply);
                true
            },
            Duration::from_secs(30),
        );
        assert!(matches!(&rescue, Rescue::Failed(e) if e.contains("stopped while saving")));
    }
    /// A worker that never answers is given up on after the wait.
    #[test]
    fn silent_worker_times_out() {
        let mut held = None;
        let rescue = ask(
            |reply| {
                // Keep the reply sender open without ever answering.
                held = Some(reply);
                true
            },
            Duration::from_millis(50),
        );
        assert!(matches!(&rescue, Rescue::Failed(e) if e.contains("did not answer")));
    }
}

/// The real worker and the real camera source, on the supplied game data.
#[cfg(test)]
mod live_tests {
    use super::super::camera_producer::{self, Controls, Initial, Producer};
    use super::super::camera_producer_live_tests::{inputs, setup};
    use super::*;
    use openmt2001::fixtures::ScratchDirectory;
    use std::time::Duration;

    const STARTUP_WAIT: Duration = Duration::from_secs(120);

    fn start(
        inputs: &Arc<SceneInputs>,
        start: WorkerStart,
        camera: CameraSample,
    ) -> (std::thread::JoinHandle<()>, LoadedInspection) {
        let (tx, rx) = mpsc::channel();
        let source = Arc::clone(inputs);
        let thread = std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(move || source.session_worker_with_sources(start, camera, tx, None, false, true))
            .unwrap();
        (thread, rx.recv_timeout(STARTUP_WAIT).unwrap().unwrap())
    }
    fn stop(thread: std::thread::JoinHandle<()>, loaded: LoadedInspection) {
        drop(loaded);
        thread.join().unwrap();
    }

    /// A running city, Options NOT open, camera source live: the stop's save is
    /// written under the emergency name with the producer's own camera pair, a
    /// second stop gets a second name, and the file loads again.
    #[test]
    #[ignore = "private supplied assets/scripts, CPU actual worker, explicit disk scratch"]
    fn running_city_without_options_writes_loadable_emergency_saves() {
        let scratch = ScratchDirectory::new("TEST_SCRATCH");
        let inputs = inputs(scratch.0.join("profiles"));
        let launch = setup(&inputs);
        let profile = launch.profile_path.clone();
        let (camera, controls) = fresh_city_camera();
        let (thread, mut loaded) = start(&inputs, WorkerStart::Fresh(launch), camera);
        let sender = loaded.fresh_session.as_ref().unwrap().clone();
        let publisher = loaded
            .camera_publisher
            .take()
            .expect("the live camera source");
        let mut parked = Some(camera_producer::new_process_owner().unwrap());
        let initial = Initial::prepare(
            None,
            Some(0),
            Controls {
                camera,
                controls,
                inertia: openmt2001::camera::BlockCameraInertia::new(camera.eye, camera.target),
                saved: false,
                building: false,
                building_angle: 0.,
                selected: None,
            },
        )
        .unwrap();
        let producer = Producer::attach(&mut parked, publisher, &initial).unwrap();
        let (reply, ready) = mpsc::channel();
        sender.send(FreshRequest::UiCameraReady { reply }).unwrap();
        ready
            .recv_timeout(Duration::from_secs(15))
            .unwrap()
            .unwrap();

        // Manual save refuses without Options; the emergency save does not.
        let (reply, refused) = mpsc::channel();
        sender
            .send(FreshRequest::SaveSelected {
                target: crate::save_menu::Target::NewName("Manual".into()),
                camera,
                capture: None,
                game_mode: 1,
                interface_mode: 0,
                reply,
            })
            .unwrap();
        assert!(
            refused
                .recv_timeout(Duration::from_secs(15))
                .unwrap()
                .is_err()
        );

        let mut paths = Vec::new();
        for _ in 0..2 {
            let rescue = ask(
                |reply| {
                    sender
                        .send(FreshRequest::EmergencySave {
                            camera,
                            game_mode: 1,
                            interface_mode: 0,
                            reply,
                        })
                        .is_ok()
                },
                Duration::from_secs(60),
            );
            let Rescue::Saved(path) = rescue else {
                panic!("emergency save failed: {rescue:?}");
            };
            paths.push(path);
        }
        assert!(paths[0].ends_with("saves/Emergency save.sav"), "{paths:?}");
        assert!(
            paths[1].ends_with("saves/Emergency save 2.sav"),
            "{paths:?}"
        );
        let bytes = std::fs::read(&paths[0]).unwrap();
        let save = openmt2001::save::SaveFile::parse(&bytes).unwrap();
        let [primary, secondary] = save.cameras().unwrap();
        let expected = producer.capture().into_records();
        assert_eq!([*primary, *secondary], expected, "the live camera pair");
        let root = paths[0].parent().unwrap().parent().unwrap();
        let names: Vec<_> = crate::save_menu::list_slots(root)
            .unwrap()
            .into_iter()
            .map(|slot| slot.name)
            .collect();
        assert!(
            names.iter().any(|name| name == "Emergency save"),
            "Load Game lists it: {names:?}"
        );

        let (owner, result) = producer.retire();
        result.unwrap();
        drop(owner);
        drop(sender);
        stop(thread, loaded);

        // The emergency save is an ordinary save: a new worker loads it.
        let (thread, loaded) = start(
            &inputs,
            WorkerStart::Saved(paths[0].clone(), Some(profile)),
            camera,
        );
        stop(thread, loaded);
    }
}
