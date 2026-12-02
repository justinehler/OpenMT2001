//! Frontend FLYBY1 level event, evaluated by the same Lua4 runtime as city hubs.
use crate::lua4::{Runtime, Value};

#[derive(Debug, PartialEq, Eq)]
pub struct Selection {
    pub hour: u32,
    pub logos: bool,
    /// Filename below the installer's Standard/Cut_scenes directory.
    pub track: String,
}

pub fn performance_cap(quality: &str) -> Result<i32, String> {
    match quality {
        "low" => Ok(0),
        "medium" => Ok(1),
        "high" => Ok(2),
        _ => Err("intro quality must be low, medium or high".into()),
    }
}

/// Offline level entry reseeds the static registry before invoking the hub
/// (4b9fa0). Startup and later attract entries share this same selection path.
pub fn select_seeded(
    source: &[u8],
    quality: Option<&str>,
    seed: u32,
    performance: impl FnMut() -> Result<i32, String>,
) -> Result<Selection, String> {
    let mut state = crate::startup_rng::Snapshot::from_seed(seed).state(0x93aee8);
    select(source, quality, &mut state, performance)
}

/// The map is already assembled by the frontend. The initialization callback
/// acknowledges that load and retains Game.SetLogos for the opening controller.
/// With no CLI quality the live process performance is read unchanged. An
/// explicit quality caps it without overwriting the process value.
/// `random_state` is the caller-owned 93aee8 stream, seeded through startup_rng.
pub fn select(
    source: &[u8],
    quality: Option<&str>,
    random_state: &mut u32,
    mut performance: impl FnMut() -> Result<i32, String>,
) -> Result<Selection, String> {
    let mut session = Session::new(source, quality, *random_state, &mut performance)?;
    *random_state = session.state.random_state;
    session.selection()
}

struct Values {
    hour: Option<u32>,
    track: Option<String>,
    logos: bool,
    random_state: u32,
    track_changed: bool,
}
impl Values {
    fn apply(
        &mut self,
        id: u32,
        args: &[Value],
        cap: Option<i32>,
        performance: &mut impl FnMut() -> Result<i32, String>,
    ) -> Result<Option<f64>, String> {
        match (id, args) {
            (1, [Value::Bytes(key)]) if key == "performance".as_bytes() => {
                let value = performance()?;
                Ok(Some(f64::from(cap.map_or(value, |cap| value.min(cap)))))
            }
            (4, [Value::Bytes(key), Value::Number(value)]) if key == b"hour" => {
                let value = crate::economy::ftol_low_word(*value) as u32;
                if value >= 24 {
                    return Err("flyby hour leaves 0..23".into());
                }
                self.hour = Some(value);
                Ok(None)
            }
            (5, _) => crate::level_script::random::zero_to(&mut self.random_state, args).map(Some),
            (6, [Value::Bytes(path)]) => {
                let path = std::str::from_utf8(path)
                    .map_err(|e| e.to_string())?
                    .replace('\\', "/")
                    .to_ascii_lowercase();
                let name = path
                    .strip_prefix("gamedata/cut_scenes/")
                    .filter(|name| !name.contains('/') && name.ends_with(".tm"))
                    .ok_or("unsupported flyby track path")?;
                self.track = Some(name.to_owned());
                self.track_changed = true;
                Ok(None)
            }
            (7, [Value::Bytes(path)])
                if path.eq_ignore_ascii_case("scripts\\maps\\intromap.lua".as_bytes()) =>
            {
                Ok(None)
            }
            (8, [value]) => {
                // Original4dad90 tests lua_tostring(-1), including numeric zero.
                self.logos = matches!(value, Value::Bytes(_));
                Ok(None)
            }
            _ => Err(format!("unsupported frontend flyby callback {id}")),
        }
    }
}

/// One hub and its Lua globals, retained across every camera route wrap.
struct Session {
    vm: Runtime,
    state: Values,
    cap: Option<i32>,
}
impl Session {
    fn new(
        source: &[u8],
        quality: Option<&str>,
        random_state: u32,
        mut performance: impl FnMut() -> Result<i32, String>,
    ) -> Result<Self, String> {
        let cap = quality.map(performance_cap).transpose()?;
        let mut vm = Runtime::new()?;
        // The ordinary script bootstrap publishes Lua4's numeric true constant.
        vm.set_number("true", 1.)?;
        vm.register_number_properties("Game", 1)?;
        vm.register_number_properties("Calendar", 3)?;
        vm.register_coerced("C_FlybyRandom", 5, "n")?;
        vm.register_coerced("C_FlybyTrack", 6, "S")?;
        vm.register_coerced("C_RunScript", 7, "S")?;
        vm.register_coerced("C_FlybyLogos", 8, "S")?;
        vm.execute("flyby tables", b"Random={}; Camera={}", &mut |_, _| {
            Err("unexpected flyby initialization callback".into())
        })?;
        vm.alias_function("Random", "ZeroTo", "C_FlybyRandom")?;
        vm.alias_function("Camera", "SetFlybyMode", "C_FlybyTrack")?;
        vm.alias_function("Game", "SetLogos", "C_FlybyLogos")?;
        for hour in 0..24 {
            vm.set_number(&format!("HOUR_{hour}"), f64::from(hour))?;
        }

        let mut state = Values {
            hour: None,
            track: None,
            logos: false,
            random_state,
            track_changed: false,
        };
        let mut handler = |id, args: &[Value]| state.apply(id, args, cap, &mut performance);
        vm.execute("FLYBY1/hub.lua", source, &mut handler)?;
        if let Some(reference) = vm.reference_function("EVENTINITIALISE_Level")? {
            vm.release_reference(reference)?;
            vm.call("EVENTINITIALISE_Level", &[], &mut handler)?;
        }
        vm.call("EVENT_Level", &[], &mut handler)?;
        Ok(Self { vm, state, cap })
    }
    fn selection(&mut self) -> Result<Selection, String> {
        Ok(Selection {
            hour: self
                .state
                .hour
                .ok_or("flyby level event did not set an hour")?,
            logos: self.state.logos,
            track: self
                .state
                .track
                .clone()
                .ok_or("flyby level event did not select a track")?,
        })
    }
    fn ended(&mut self, performance: i32) -> Result<Completion, String> {
        self.state.track_changed = false;
        let state = &mut self.state;
        let cap = self.cap;
        let handled = self
            .vm
            .dispatch_catch("CATCHEVENT_FlybyEnded", 0, &mut |id, args| {
                state.apply(id, args, cap, &mut || Ok(performance))
            })?;
        Ok(Completion {
            handled,
            track_changed: self.state.track_changed,
            selection: self.selection()?,
        })
    }
}

pub struct Completion {
    pub handled: bool,
    pub track_changed: bool,
    pub selection: Selection,
}

enum Request {
    End(i32, std::sync::mpsc::Sender<Result<Completion, String>>),
    Stop,
}

/// Lua4 stays on the thread that created it. The movable frontend asset owner
/// retains this endpoint, including while assets are prepared off the UI thread.
pub struct Retained {
    sender: std::sync::mpsc::Sender<Request>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Retained {
    pub fn start(
        source: Vec<u8>,
        quality: Option<String>,
        seed: u32,
        performance: i32,
    ) -> Result<(Selection, Self), String> {
        let (sender, requests) = std::sync::mpsc::channel();
        let (ready, result) = std::sync::mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("flyby-script".into())
            .spawn(move || {
                let random = crate::startup_rng::Snapshot::from_seed(seed).state(0x93aee8);
                let session = Session::new(&source, quality.as_deref(), random, || Ok(performance));
                let mut session = match session {
                    Ok(mut session) => match session.selection() {
                        Ok(selection) => {
                            if ready.send(Ok(selection)).is_err() {
                                return;
                            }
                            session
                        }
                        Err(error) => {
                            let _ = ready.send(Err(error));
                            return;
                        }
                    },
                    Err(error) => {
                        let _ = ready.send(Err(error));
                        return;
                    }
                };
                while let Ok(request) = requests.recv() {
                    match request {
                        Request::End(performance, reply) => {
                            let _ = reply.send(session.ended(performance));
                        }
                        Request::Stop => break,
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let retained = Self {
            sender,
            worker: Some(worker),
        };
        let selection = result.recv().map_err(|_| "flyby script startup closed")??;
        Ok((selection, retained))
    }
    pub fn ended(&self, performance: i32) -> Result<Completion, String> {
        let (reply, result) = std::sync::mpsc::channel();
        self.sender
            .send(Request::End(performance, reply))
            .map_err(|_| "flyby script worker closed")?;
        result
            .recv()
            .map_err(|_| "flyby script completion closed")?
    }
}
impl Drop for Retained {
    fn drop(&mut self) {
        let _ = self.sender.send(Request::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Authored fixture: independent table dispatch exercises the host API in CI.
    const HUB: &[u8] = br#"
        function EVENTINITIALISE_Level()
            C_RunScript("scripts\\maps\\intromap.lua")
            Game.SetLogos(true)
        end
        function EVENT_Level()
            local index = Random.ZeroTo(Game.performance) + 1
            local hours = {HOUR_12, HOUR_20, HOUR_8}
            local tracks = {"low", "medium", "high"}
            Calendar.hour = hours[index]
            Camera.SetFlybyMode("gamedata/cut_scenes/intro_" .. tracks[index] .. ".tm")
        end
    "#;

    #[test]
    fn attract_entry_reseeds_and_runs_the_shared_hub_selection() {
        let mut tracks = std::collections::BTreeSet::new();
        for seed in 1..=64 {
            let selection = select_seeded(HUB, None, seed, || Ok(2)).unwrap();
            assert!(selection.logos);
            assert_eq!(selection, select_seeded(HUB, None, seed, || Ok(2)).unwrap());
            tracks.insert(selection.track);
            let low = select_seeded(HUB, Some("low"), seed, || Ok(2)).unwrap();
            assert_eq!(low.track, "intro_low.tm");
            assert_eq!(low.hour, 12);
        }
        assert_eq!(tracks.len(), 3);
    }

    fn check_selections(source: &[u8]) {
        for performance in 0..=2 {
            for (quality, cap) in [
                (None, performance),
                (Some("low"), 0),
                (Some("medium"), performance.min(1)),
                (Some("high"), performance),
            ] {
                let mut seen = [false; 3];
                // Fixed startup seeds cover every allowed draw, using the same
                // static-node initialization and RNG as the frontend and results.
                for seed in 0..64 {
                    let mut state = crate::startup_rng::Snapshot::from_seed(seed).state(0x93aee8);
                    let mut expected_state = state;
                    let draw = crate::level_script::random::zero_to(
                        &mut expected_state,
                        &[Value::Number(f64::from(cap))],
                    )
                    .unwrap() as usize;
                    let selected = select(source, quality, &mut state, || Ok(performance)).unwrap();
                    assert_eq!(selected.hour, [12, 20, 8][draw]);
                    assert!(selected.logos);
                    assert_eq!(
                        selected.track,
                        ["intro_low.tm", "intro_medium.tm", "intro_high.tm"][draw]
                    );
                    assert_eq!(state, expected_state, "exactly one RNG draw");
                    seen[draw] = true;
                }
                for (draw, seen) in seen.into_iter().enumerate() {
                    assert_eq!(
                        seen,
                        draw <= cap as usize,
                        "performance {performance}, {quality:?}, draw {draw}"
                    );
                }
            }
        }
    }

    #[test]
    fn default_follows_process_performance_and_explicit_quality_caps_it() {
        check_selections(HUB);
        assert!(performance_cap("ultra").is_err());
    }

    #[test]
    fn uncapped_performance_is_read_live_without_an_implicit_high_cap() {
        let source = br#"function EVENT_Level()
            Calendar.hour=Game.performance
            Camera.SetFlybyMode("gamedata/cut_scenes/custom.tm")
        end"#;
        let mut performance = 3;
        let mut read = || {
            performance += 1;
            Ok(performance)
        };
        let mut state = 123;
        assert_eq!(select(source, None, &mut state, &mut read).unwrap().hour, 4);
        assert_eq!(select(source, None, &mut state, &mut read).unwrap().hour, 5);
        assert_eq!(
            select(source, Some("high"), &mut state, read).unwrap().hour,
            2
        );
        assert_eq!(state, 123);
        assert!(select(HUB, None, &mut 0, || Err("owner absent".into())).is_err());
        assert!(select(HUB, Some("high"), &mut 0, || Err("owner absent".into())).is_err());
    }

    #[test]
    fn script_controls_selection_instead_of_a_native_lookup() {
        let source = br#"function EVENT_Level()
            Calendar.hour=HOUR_3
            Camera.SetFlybyMode("gamedata\\cut_scenes\\custom.tm")
        end"#;
        let mut state = 123;
        let selected = select(source, Some("low"), &mut state, || Ok(2)).unwrap();
        assert_eq!(selected.hour, 3);
        assert_eq!(selected.track, "custom.tm");
        assert_eq!(state, 123);
        assert!(!selected.logos);
    }

    #[test]
    fn initialization_controls_logos_using_native_string_convertibility() {
        for (value, expected) in [("nil", false), ("0", true), ("true", true), ("''", true)] {
            let source = format!(
                "function EVENTINITIALISE_Level() Game.SetLogos({value}) end\n\
                 function EVENT_Level() Calendar.hour=HOUR_3\n\
                 Camera.SetFlybyMode('gamedata/cut_scenes/custom.tm') end"
            );
            let selected = select(source.as_bytes(), None, &mut 0, || Ok(0)).unwrap();
            assert_eq!(selected.logos, expected, "{value}");
        }
    }

    #[test]
    #[ignore = "requires supplied original FLYBY1 hub script"]
    fn original_level_event_follows_process_performance_and_explicit_caps() {
        let source =
            std::fs::read(crate::fixtures::path("SCRIPTS").join("FLYBY1/hub.lua")).unwrap();
        check_selections(&source);
    }
}
