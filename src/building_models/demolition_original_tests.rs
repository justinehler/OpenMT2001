//! Replay captured pending transitions with geometry rebuilt from original saves.
//! The fixture contains input.sav and samples/<tick>.bin for each case. A sample
//! is the native pending blob followed by the selected runtime building record.
//! It covers model-derived sinking and final removal, independently of AI work.
use super::*;
use crate::pending_world::{Controls, Event, State};
use std::fs;

#[test]
#[ignore = "requires private saved demolition timing captures and original models"]
fn matches_original_saved_demolition_timing() {
    let read = |key| fs::read(crate::fixtures::path(key)).unwrap();
    let exe = read("EXE");
    let image = crate::pe::PeImage::parse(&exe).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let build = read("BUILD_FILE");
    let file = crate::build_file::BuildFile::parse(&build).unwrap();
    let mut cases = fs::read_dir(crate::fixtures::path("NATIVE_DEMOLITION_TIMING"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect::<Vec<_>>();
    cases.sort();
    assert!(cases.len() >= 2, "need residential and retail captures");
    for case in cases {
        let input = fs::read(case.join("input.sav")).unwrap();
        let save = crate::save::SaveFile::parse(&input).unwrap();
        let mut samples = fs::read_dir(case.join("samples"))
            .unwrap()
            .map(|entry| {
                let path = entry.unwrap().path();
                let tick = path
                    .file_stem()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .parse::<u32>()
                    .unwrap();
                (tick, path)
            })
            .collect::<Vec<_>>();
        samples.sort_by_key(|(tick, _)| *tick);
        assert!(
            samples.len() > 2,
            "need pre-sink, transition and cleared samples"
        );
        let first = fs::read(&samples[0].1).unwrap();
        assert_eq!(first.len(), 0xe04 + 916);
        let mut pending = State::from_bytes(&first[..0xe04]).unwrap();
        let slot = pending.records.iter().position(|row| row[2] == 2).unwrap();
        let building = pending.records[slot][1] as usize;
        let saved = save
            .buildings()
            .unwrap()
            .into_iter()
            .find(|row| row.slot == building)
            .unwrap();
        let scene = SceneBuilding::from_saved(&saved, &board, &file).unwrap();
        let mut models = Models::default();
        let model = models.register(&scene).unwrap();
        // Resolve the retained registration as the live pending consumer does.
        let model = RegisteredModel::from_definition(
            model.handle,
            &models.models[model.handle as usize - 1].definition,
        )
        .unwrap();
        let height = models.demolition_height(model).unwrap();
        let mut records = vec![[0; 916]; 600];
        records[building].copy_from_slice(&first[0xe04..]);
        let mut controls = Controls {
            network_enabled: false,
            network_override: false,
            effect_model_reference: 0,
        };
        let mut tick = samples[0].0;
        let mut saw_sinking = false;
        let mut saw_countdown = false;
        let mut removed = false;
        for (target, path) in samples.into_iter().skip(1) {
            while tick < target {
                pending
                    .advance(&mut records, &mut controls, |event, _, _, _| match event {
                        Event::ModelHeight { building: id } => {
                            assert_eq!(id, building);
                            Ok(height.to_bits())
                        }
                        Event::Remove { building_id, .. } => {
                            assert_eq!(building_id as usize, building);
                            removed = true;
                            Ok(0)
                        }
                        Event::CreateEffect { .. } | Event::Progress { .. } => Ok(0),
                        Event::Complete { .. } => {
                            panic!("unexpected construction in demolition replay")
                        }
                    })
                    .unwrap();
                tick += 1;
            }
            let bytes = fs::read(path).unwrap();
            assert_eq!(bytes.len(), first.len());
            let expected = State::from_bytes(&bytes[..0xe04]).unwrap();
            for (field, (actual, expected)) in pending.records[slot]
                .iter()
                .zip(expected.records[slot])
                .enumerate()
            {
                assert_eq!(
                    *actual, expected,
                    "case {case:?} tick {tick}: pending[{slot}][{field}]"
                );
            }
            if expected.records[slot][2] != 0 {
                saw_sinking |= expected.records[slot][3] == 2;
                saw_countdown |= expected.records[slot][3] == 1;
                for offset in [0x14, 0x5c] {
                    assert_eq!(
                        &records[building][offset..offset + 4],
                        &bytes[0xe04 + offset..0xe04 + offset + 4],
                        "case {case:?} tick {tick}: building[{building}]+{offset:x}"
                    );
                }
            }
        }
        assert!(
            saw_sinking && saw_countdown && removed,
            "case {case:?}: incomplete lifecycle"
        );
        assert_eq!(pending.records[slot][2], 0);
    }
}
