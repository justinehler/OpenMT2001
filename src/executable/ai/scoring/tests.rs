use super::*;
use crate::pe::PeImage;

const BASE: u32 = 0x700000;
const CODE: usize = 0x200;
const DATA: usize = CODE + ROUTINES * WINDOW + 0x200;

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// Authored routines: the matched instruction forms with unrelated operand
/// bytes, then address operands that name authored data.
struct Fixture {
    bytes: Vec<u8>,
    next: usize,
}
impl Fixture {
    fn new() -> Self {
        let data_length = 0x4000;
        let mut bytes = vec![0x90; DATA + data_length];
        bytes[..CODE].fill(0);
        bytes[DATA..].fill(0);
        bytes[..2].copy_from_slice(b"MZ");
        put(&mut bytes, 0x3c, 0x80);
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
        bytes[0x86..0x88].copy_from_slice(&2u16.to_le_bytes());
        bytes[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
        bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
        put(&mut bytes, 0xb4, BASE);
        for (header, offset, length, flags) in [
            (0x180, CODE, DATA - CODE, 0x6000_0020),
            (0x1a8, DATA, data_length, 0x4000_0040),
        ] {
            put(&mut bytes, header, length as u32);
            put(&mut bytes, header + 4, offset as u32 + 0x1000);
            put(&mut bytes, header + 8, length as u32);
            put(&mut bytes, header + 12, offset as u32);
            put(&mut bytes, header + 28, flags);
        }
        Self {
            bytes,
            next: DATA + 0x40,
        }
    }
    /// Reserve authored data, returning its file offset and address.
    fn data(&mut self, length: usize) -> (usize, u32) {
        let at = self.next;
        self.next += length.next_multiple_of(8);
        (at, BASE + 0x1000 + at as u32)
    }
    fn float(&mut self, value: f32) -> u32 {
        let (at, address) = self.data(4);
        put(&mut self.bytes, at, value.to_bits());
        address
    }
    /// Write one routine. `gaps` leaves bytes before the operand at each index.
    fn routine(&mut self, routine: Routine, operands: &[(Form, u32)], gaps: &[(usize, usize)]) {
        let mut at = CODE + routine as usize * WINDOW;
        self.bytes[at..at + WINDOW].fill(0x90);
        let mut operands = operands.iter().enumerate().peekable();
        for (step, (fixed, length)) in SHAPES[routine as usize].iter().enumerate() {
            self.bytes[at..at + length].fill(0x11 + step as u8);
            self.bytes[at..at + fixed.len()].copy_from_slice(fixed);
            // A matched instruction may itself name the routine's first input.
            if let Some((_, (form, address))) = operands.peek()
                && form.encoding().0 == *fixed
            {
                put(&mut self.bytes, at + fixed.len(), *address);
                operands.next();
            }
            at += length;
        }
        at += 16;
        for (index, (form, address)) in operands {
            at += gaps
                .iter()
                .find(|(before, _)| *before == index)
                .map_or(0, |(_, gap)| *gap);
            let (fixed, mask) = form.encoding();
            self.bytes[at..at + fixed.len()].copy_from_slice(fixed);
            if mask != 0xff {
                // Any registers: destination three, base six.
                self.bytes[at + 1] |= 3 << 3 | 6;
            }
            put(&mut self.bytes, at + fixed.len(), *address);
            at += fixed.len() + 4;
        }
    }
}

/// Builds order the investment multiplies differently.
#[derive(Clone, Copy)]
enum Layout {
    ChainLast,
    ChainSplit,
}

fn fixture(seed: f32, layout: Layout) -> Fixture {
    use Form::*;
    let mut f = Fixture::new();
    // A distinct authored value for the n-th input of a routine.
    let value = |routine: Routine, nth: usize| seed + routine as usize as f32 * 100. + nth as f32;
    let simple = |f: &mut Fixture, routine: Routine, forms: &[Form]| {
        let operands: Vec<_> = forms
            .iter()
            .enumerate()
            .map(|(nth, form)| (*form, f.float(value(routine, nth))))
            .collect();
        f.routine(routine, &operands, &[]);
    };
    simple(&mut f, Routine::Classify, &[Load; 26]);
    simple(&mut f, Routine::Affordability, &[Multiply, Compare]);
    simple(&mut f, Routine::FinalBudget, &[Multiply; 4]);
    // Minima are numbers zero to two, the chain three to six.
    let (order, gaps): ([usize; 7], &[(usize, usize)]) = match layout {
        Layout::ChainLast => ([0, 1, 2, 3, 4, 5, 6], &[(1, 8), (2, 8), (3, 8)]),
        Layout::ChainSplit => ([0, 1, 3, 4, 2, 5, 6], &[(1, 8), (2, 8), (4, 8), (5, 8)]),
    };
    let operands: Vec<_> = order
        .iter()
        .map(|&nth| (Multiply, f.float(value(Routine::Investment, nth))))
        .collect();
    f.routine(Routine::Investment, &operands, gaps);
    simple(&mut f, Routine::History, &[ComparePop, Multiply, Multiply]);
    let mut operands: Vec<_> = [Multiply, Multiply, Multiply, Multiply, Add]
        .iter()
        .enumerate()
        .map(|(nth, form)| (*form, f.float(value(Routine::Ownership, nth))))
        .collect();
    let (at, double) = f.data(8);
    f.bytes[at..at + 8].copy_from_slice(&f64::from(seed + 0.5).to_le_bytes());
    operands.push((AddDouble, double));
    operands.push((Multiply, f.float(value(Routine::Ownership, 6))));
    operands.push((Add, f.float(value(Routine::Ownership, 7))));
    f.routine(Routine::Ownership, &operands, &[]);
    simple(
        &mut f,
        Routine::Liquidity,
        &[Compare, Multiply, Multiply, Multiply, Multiply],
    );
    simple(&mut f, Routine::Lease, &[Multiply; 5]);
    simple(&mut f, Routine::Poll, &[Multiply]);
    let percent = f.float(seed + 0.25);
    f.routine(
        Routine::Evaluate,
        &[(Multiply, percent), (Multiply, percent)],
        &[],
    );
    simple(
        &mut f,
        Routine::Acquisition,
        &[Add, Multiply, Add, Add, Multiply],
    );
    simple(
        &mut f,
        Routine::Housing,
        &[Multiply, Multiply, Multiply, Multiply, Add, ComparePop],
    );
    simple(&mut f, Routine::Rank, &[Subtract, ReverseDivide, Add]);
    simple(&mut f, Routine::RankLimit, &[Multiply]);
    simple(
        &mut f,
        Routine::Fill,
        &[Load, Add, Multiply, Multiply, ComparePop],
    );
    simple(&mut f, Routine::BuildGate, &[Multiply, ComparePop]);
    simple(&mut f, Routine::BuyGate, &[Multiply, ComparePop]);

    let (day, day_address) = f.data(31);
    let (night, night_address) = f.data(31);
    for id in 0..31 {
        f.bytes[day + id] = u8::from(id % 3 == 0);
        f.bytes[night + id] = u8::from(id % 5 == 0);
    }
    let (row, row_address) = f.data(32);
    f.bytes[row] = 1;
    let coverage = f.float(value(Routine::Coverage, 3));
    f.routine(
        Routine::Coverage,
        &[
            (IndexedByte, day_address),
            (IndexedByte, night_address),
            (ScaledByte, row_address + 28),
            (Multiply, coverage),
        ],
        &[],
    );

    let [base, income, floor, bias] = [1., 2., 3., 4.].map(|n| f.float(seed + n));
    f.routine(
        Routine::Strategic,
        &[
            (Load, base),
            (Multiply, income),
            (Compare, floor),
            (Subtract, bias),
            (Multiply, income),
            (Compare, floor),
        ],
        &[],
    );
    simple(&mut f, Routine::Targets, &[Multiply]);
    simple(&mut f, Routine::HistoryStart, &[Load]);

    // Transport first in the code; each operand names its table's last word.
    let mut tables = [0; 2];
    for (table, ids) in tables.iter_mut().zip([[7u32, 9, 11, 13], [20, 22, 24, 26]]) {
        let (at, address) = f.data(16);
        for (index, id) in ids.iter().enumerate() {
            put(&mut f.bytes, at + 12 - index * 4, *id);
        }
        *table = address + 12;
    }
    let utility = f.float(seed + 0.75);
    f.routine(
        Routine::Utility,
        &[
            (IndexedWord, tables[0]),
            (IndexedWord, tables[1]),
            (Multiply, utility),
            (Multiply, utility),
            (Multiply, utility),
        ],
        &[],
    );

    let (rows, rows_address) = f.data(7 * 788);
    for (index, byte) in f.bytes[rows..rows + 7 * 788].iter_mut().enumerate() {
        *byte = (index % 251) as u8;
    }
    f.routine(Routine::Stage, &[(ScaledRow, rows_address)], &[]);
    f
}

fn products(bytes: &[u8]) -> Products {
    discover(PeImage::parse(bytes).unwrap().raw())
}

#[test]
fn inputs_come_from_each_routine_operand() {
    let seed = 3.;
    let found = products(&fixture(seed, Layout::ChainLast).bytes);
    let value = |routine: Routine, nth: usize| seed + routine as usize as f32 * 100. + nth as f32;

    let classes = found.classes.unwrap();
    assert_eq!(classes.fallback, value(Routine::Classify, 0));
    assert_eq!(classes.last_class, value(Routine::Classify, 25));
    assert_eq!(classes.by_class[1][2], value(Routine::Classify, 3));
    assert_eq!(
        classes.by_class[4],
        [10, 11, 7].map(|n| value(Routine::Classify, n))
    );
    assert_eq!(classes.by_class[5], [classes.fallback; 3]);

    let limits = found.limits.unwrap();
    assert_eq!(limits.reduced_floor, value(Routine::Affordability, 1));
    assert_eq!(limits.second_state_scale, value(Routine::FinalBudget, 2));
    assert_eq!(limits.final_percent, seed + 0.25);

    let scores = found.scores.unwrap();
    assert_eq!(
        scores.investment_minimum,
        [0, 1, 2].map(|n| value(Routine::Investment, n))
    );
    assert_eq!(
        scores.investment_scales,
        [3, 4, 5, 6].map(|n| value(Routine::Investment, n))
    );
    assert_eq!(scores.ownership_rank_rounding, f64::from(seed + 0.5));
    assert_eq!(scores.ownership_cost_scale, value(Routine::Ownership, 6));
    assert_eq!(scores.ownership_cost_offset, value(Routine::Ownership, 7));
    assert_eq!(scores.lease_percent, value(Routine::Lease, 4));

    let targets = found.targets.unwrap();
    assert_eq!(targets.shortfall_base, seed + 1.);
    assert_eq!(targets.surplus_bias, seed + 4.);
    assert_eq!(
        targets.utility_categories,
        [[20, 22, 24, 26], [7, 9, 11, 13]]
    );

    let candidates = found.candidates.unwrap();
    assert_eq!(
        candidates.acquisition_margin,
        value(Routine::Acquisition, 3)
    );
    assert_eq!(candidates.fill_start, value(Routine::Fill, 0));
    assert_eq!(candidates.buy_gate_threshold, value(Routine::BuyGate, 1));
    for id in 0..31 {
        assert_eq!(candidates.counts_by_day[id], id % 3 != 0);
        assert_eq!(candidates.counts_by_night[id], id % 5 == 0);
    }
    assert!(candidates.unnamed_commodity_active);

    let templates = found.templates.unwrap();
    assert_eq!(templates.rows[1][0], (788 % 251) as u8);
}

#[test]
fn another_instruction_order_and_other_values_give_the_same_roles() {
    let first = products(&fixture(3., Layout::ChainLast).bytes);
    let split = products(&fixture(3., Layout::ChainSplit).bytes);
    assert_eq!(split.scores.unwrap(), first.scores.unwrap());
    let changed = products(&fixture(5., Layout::ChainSplit).bytes);
    assert_eq!(
        changed.scores.unwrap().poll_scale,
        first.scores.unwrap().poll_scale + 2.
    );
}

#[test]
fn absent_repeated_and_disagreeing_code_is_not_guessed() {
    let clean = fixture(3., Layout::ChainLast).bytes;
    let lease = CODE + Routine::Lease as usize * WINDOW;

    let mut absent = clean.clone();
    absent[lease] = 0x90;
    let found = products(&absent);
    assert_eq!(found.scores, Err(Absence::Missing));
    assert!(found.limits.is_ok());

    let mut repeated = clean.clone();
    let spare = CODE + ROUTINES * WINDOW;
    repeated.copy_within(lease..lease + 32, spare);
    assert_eq!(products(&repeated).scores, Err(Absence::Ambiguous));

    // The two final multiplies of a valuation name different values.
    let mut disagreeing = fixture(3., Layout::ChainLast);
    let [one, two] = [1., 2.].map(|n| disagreeing.float(n));
    disagreeing.routine(
        Routine::Evaluate,
        &[(Form::Multiply, one), (Form::Multiply, two)],
        &[],
    );
    assert_eq!(products(&disagreeing.bytes).limits, Err(Absence::Malformed));
}

/// The older reads named fixed positions of the 1.4 executable; discovery from
/// the code must give those inputs bit for bit.
#[test]
#[ignore = "requires the original 1.4 executable"]
fn original_inputs_match_the_1_4_positions() {
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let image = PeImage::parse(&bytes).unwrap();
    let found = discover(image.raw());
    let legacy = crate::game_data::testing::authored_ai(&bytes).unwrap();
    fn same<T: crate::game_data::GameItem + std::fmt::Debug>(
        found: Result<T>,
        legacy: &crate::game_data::GameDataStore,
        key: crate::game_data::ItemKey<T>,
    ) {
        // Debug text distinguishes every finite float's bits, signed zero too.
        assert_eq!(
            format!("{:?}", found.unwrap()),
            format!("{:?}", legacy.get(key).unwrap())
        );
    }
    same(found.classes, &legacy, VALUATION_CLASSES);
    same(found.limits, &legacy, VALUATION_LIMITS);
    same(found.scores, &legacy, VALUATION_SCORES);
    same(found.targets, &legacy, TARGET_PARAMETERS);
    same(found.candidates, &legacy, CANDIDATE_PARAMETERS);
    same(found.templates, &legacy, STRATEGY_TEMPLATES);
}
