use super::*;
use crate::executable::model_references::tests::{CODE, Fixture};
use crate::{executable::notice::Report, game_data::GameDataStore};

/// Invented coordinates, and an invented direction of unit length.
const STANDING: [f32; 3] = [1234.567, -76.543, 8765.431];
const SEATED: [f32; 3] = [-2345.678, 87.654, -6543.219];
const EMITTER: [f32; 3] = [3456.789, -98.765, 4321.987];
const SUN: [f32; 3] = [-0.48, 0.64, -0.6];

fn stores(f: &mut Fixture, slot: u8, values: [f32; 3]) {
    for (index, value) in values.into_iter().enumerate() {
        f.emit(&[0xc7, 0x44, 0x24, slot + index as u8 * 4]);
        f.emit(&value.to_le_bytes());
    }
}

fn emitter_code(f: &mut Fixture, position: [f32; 3]) {
    f.emit(&[0x56, 0x6a, 0]); // push esi; push 0
    stores(f, 0x30, position);
    f.call(CODE + 0xff00);
    f.emit(&[0x83, 0xc4, 8]); // add esp, 8
}

fn sun_code(f: &mut Fixture, direction: [f32; 3]) {
    f.emit(&[0x8b, 0x32]); // mov esi, [edx]
    stores(f, 0x20, direction);
    f.emit(&[0xff, 0x96, 0x44, 0, 0, 0]); // call [esi + 0x44]
}

fn actor_code(f: &mut Fixture, standing: [f32; 3], seated: [f32; 3]) {
    f.emit(&[0x83, 0xff, 7]); // cmp edi, 7
    f.emit(&[0xc7, 0x05, 0x40, 0x20, 0x41, 0, 0x11, 0, 0, 0]); // mov [flag], 0x11
    stores(f, 0x10, standing);
    f.emit(&[0x88, 0x9c, 0x24, 0x90, 0, 0, 0]); // mov [esp + 0x90], bl
    f.emit(&[0x75, 2]); // jne
    f.emit(&[0x90; 40]);
    f.emit(&[0x80, 0xc9, 4, 0x56]); // or cl, 4; push esi
    stores(f, 0x18, seated);
}

fn fixture(shift: usize) -> Fixture {
    let mut f = Fixture::new();
    f.cursor += shift;
    emitter_code(&mut f, EMITTER);
    f.emit(&[0x90; 20]);
    sun_code(&mut f, SUN);
    f.emit(&[0x90; 20]);
    actor_code(&mut f, STANDING, SEATED);
    f
}

fn found<T: Ord>(f: &Fixture, decode: impl Fn(&[u8]) -> Option<T>) -> Result<T, Absence> {
    scan(&RawPe::parse(&f.bytes).unwrap(), decode)
}

#[test]
fn moved_routines_yield_their_own_coordinates() {
    for shift in [0, 0x1000] {
        let f = fixture(shift);
        assert_eq!(found(&f, smoke_emitter), Ok(bits(EMITTER)));
        assert_eq!(found(&f, auction_sun), Ok(bits(SUN)));
        assert_eq!(found(&f, result_actors), Ok([bits(STANDING), bits(SEATED)]));
    }
}

#[test]
fn absent_and_competing_routines_are_refused() {
    let empty = Fixture::new();
    assert_eq!(found(&empty, smoke_emitter), Err(Absence::Missing));
    assert_eq!(found(&empty, auction_sun), Err(Absence::Missing));
    assert_eq!(found(&empty, result_actors), Err(Absence::Missing));

    // A repeated routine agrees with itself.
    let mut f = fixture(0);
    emitter_code(&mut f, EMITTER);
    assert_eq!(found(&f, smoke_emitter), Ok(bits(EMITTER)));

    emitter_code(&mut f, SEATED);
    sun_code(&mut f, [SUN[2], SUN[0], SUN[1]]);
    actor_code(&mut f, SEATED, STANDING);
    assert_eq!(found(&f, smoke_emitter), Err(Absence::Ambiguous));
    assert_eq!(found(&f, auction_sun), Err(Absence::Ambiguous));
    assert_eq!(found(&f, result_actors), Err(Absence::Ambiguous));
}

#[test]
fn unusable_values_are_not_read() {
    let mut f = Fixture::new();
    let broken = [EMITTER[0], f32::NAN, EMITTER[2]];
    emitter_code(&mut f, broken);
    actor_code(&mut f, STANDING, broken);
    // A stored triple that is no direction.
    sun_code(&mut f, EMITTER);
    assert_eq!(found(&f, smoke_emitter), Err(Absence::Missing));
    assert_eq!(found(&f, auction_sun), Err(Absence::Missing));
    assert_eq!(found(&f, result_actors), Err(Absence::Missing));
}

fn store(bytes: &[u8]) -> GameDataStore {
    let mut builder = StoreBuilder::new(Report::default());
    register(&RawPe::parse(bytes).unwrap(), &mut builder).unwrap();
    builder.finish().unwrap()
}

#[test]
fn unlocated_values_leave_the_items_unavailable() {
    let store = store(&Fixture::new().bytes);
    assert!(store.get(RESULT_ACTOR_POSITIONS).is_err());
    assert!(store.get(AUCTION_SUN).is_err());
    assert!(store.get(SMOKE_EMITTER).is_err());
}

#[test]
#[ignore = "requires supplied executable versions"]
fn original_coordinates_equal_each_builds_own_fields() {
    // File offsets of the first stored constant of each routine.
    for (key, standing, seated, emitter, sun) in [
        ("EXE_10", 0xae128, 0xae1a5, 0xadad9, 0xaf592),
        ("EXE_12", 0xaf858, 0xaf8d5, 0xaf089, 0xb0c82),
        ("EXE_13", 0xb2028, 0xb20a5, 0xb19d9, 0xb3452),
        ("EXE", 0xb3168, 0xb31e5, 0xb2b19, 0xb4592),
    ] {
        let bytes = std::fs::read(crate::fixtures::path(key)).unwrap();
        let store = store(&bytes);
        let own = |at: usize| {
            std::array::from_fn::<_, 3, _>(|axis| word(&bytes, at + axis * STORE).unwrap())
        };
        let actors = store.get(RESULT_ACTOR_POSITIONS).unwrap();
        assert!(
            bits(actors.standing) == own(standing) && bits(actors.seated) == own(seated),
            "build {key} result actors"
        );
        assert!(
            bits(store.get(SMOKE_EMITTER).unwrap().position) == own(emitter),
            "build {key} smoke emitter"
        );
        assert!(
            bits(store.get(AUCTION_SUN).unwrap().direction) == own(sun),
            "build {key} auction light"
        );
    }
}
