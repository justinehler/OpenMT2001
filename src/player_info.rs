//! Read-only original412810 financial report over saved player ledger banks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub style: u32,
    pub label: u32,
    pub amount: u32,
}
/// One displayed line of the finance list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub row: Row,
    /// Original 430240 marks the next entry with state 3; the list update
    /// (UiCaseZeroList::update) then draws a 1 px rule two units below that
    /// entry's top. The marker itself is not an entry.
    pub rule: bool,
}
/// Lay out `report` rows as list lines. Style 2 (430240) only places a rule
/// above the following line; style 3 (430210) writes a space line into both
/// text columns, so it remains an empty line.
pub fn lines(rows: &[Row]) -> Vec<Line> {
    let mut rule = false;
    let mut out = Vec::with_capacity(rows.len());
    for &row in rows {
        if row.style == 2 {
            rule = true;
        } else {
            out.push(Line { row, rule });
            rule = false;
        }
    }
    out
}
pub fn report(saved: &[u8; 440], today: bool) -> Result<Vec<Row>, String> {
    let current = usize::from(saved[0x140]);
    if current > 1 {
        return Err("saved player ledger selector leaves banks".into());
    }
    let bank = if today { current } else { 1 - current };
    let get = |runtime: usize| -> Result<f32, String> {
        let at = runtime - 4 + bank * 152;
        let value = f32::from_le_bytes(saved[at..at + 4].try_into().unwrap());
        if !value.is_finite() {
            return Err("non-finite saved report value".into());
        }
        Ok(value)
    };
    let add = |a: f32, b: f32| (f64::from(a) + f64::from(b)) as f32;
    let sum = |offsets: &[usize]| -> Result<f32, String> {
        let mut value = crate::x87::Sum::from_f32(get(offsets[0])?)?;
        if !today {
            value.add_f32(0.)?;
        }
        for &at in &offsets[1..] {
            value.add_f32(get(at)?)?;
        }
        Ok(value.to_f32())
    };
    let mut rows = vec![Row {
        style: 1,
        label: 0x25,
        amount: 0,
    }];
    let mut append = |label: u32, value: f32, always: bool| {
        if always || value != 0. {
            rows.push(Row {
                style: 0,
                label,
                amount: value.to_bits(),
            });
        }
    };
    for (label, offset) in [(0x26, 0xa0), (0x486, 0x9c), (0x5bb, 0x98)] {
        append(label, get(offset)?, true);
    }
    append(0x50, sum(&[0x78, 0x80, 0x7c, 0x84])?, false);
    append(0x4f, sum(&[0x88, 0x8c, 0x90, 0x94])?, false);
    for (label, offset) in [(0x27, 0x70), (0x5b, 0x6c), (0x708, 0x74), (0x5c, 0xa4)] {
        append(label, get(offset)?, false);
    }
    let mut income = 0.;
    for category in 22..37 {
        income = add(income, get(0x14 + category * 4)?);
    }
    rows.push(Row {
        style: 2,
        label: 0,
        amount: 0,
    });
    rows.push(Row {
        style: 0,
        label: 0x3f,
        amount: income.to_bits(),
    });
    rows.push(Row {
        style: 3,
        label: 0,
        amount: 0,
    });
    rows.push(Row {
        style: 1,
        label: 0x43,
        amount: 0,
    });
    let mut append = |label: u32, value: f32, always: bool| {
        if always || value != 0. {
            rows.push(Row {
                style: 0,
                label,
                amount: (-value).to_bits(),
            });
        }
    };
    append(0x4a, get(0x58)?, true);
    append(0x49, get(0x4c)?, true);
    append(0x50, sum(&[0x24, 0x2c, 0x28, 0x30])?, false);
    append(0x28, get(0x14)?, false);
    append(
        0x5bc,
        (f64::from(get(0x44)?) + f64::from(get(0x54)?) + f64::from(get(0x18)?)) as f32,
        false,
    );
    // 412810: Buy out (category3), Chance Cards (18), Spoilage (19).
    // Like Building Work above, these rows are omitted when their bank is zero.
    for (label, offset) in [(0x5b, 0x20), (0x5c, 0x5c), (0x5bd, 0x60)] {
        append(label, get(offset)?, false);
    }
    let mut costs = 0.;
    for category in 0..21 {
        costs = add(costs, get(0x14 + category * 4)?);
    }
    rows.push(Row {
        style: 2,
        label: 0,
        amount: 0,
    });
    rows.push(Row {
        style: 0,
        label: 0x40,
        amount: (-costs).to_bits(),
    });
    Ok(rows)
}
/// Original40f1d0: active current player first, then active roster slots.
pub fn player_order(active: &[bool], current: Option<usize>) -> Vec<usize> {
    let first = current.filter(|&i| active.get(i) == Some(&true));
    first
        .into_iter()
        .chain(
            active
                .iter()
                .enumerate()
                .filter_map(|(i, &on)| (on && Some(i) != first).then_some(i)),
        )
        .collect()
}
/// Original40ff70 uses13% of the button extent, not absolute coordinates.
pub fn portrait_inset(bounds: [f32; 4]) -> Result<[f32; 4], String> {
    use crate::x87::Sum;
    let mut out = bounds;
    for axis in 0..2 {
        let mut extent = Sum::from_f32(bounds[axis + 2])?;
        extent.add(Sum::from_f32(bounds[axis])?.negated());
        extent.mul(Sum::from_f64(0.13)?);
        let mut left = Sum::from_f32(bounds[axis])?;
        left.add(extent);
        let mut right = Sum::from_f32(bounds[axis + 2])?;
        right.add(extent.negated());
        out[axis] = left.to_f32();
        out[axis + 2] = right.to_f32();
    }
    Ok(out)
}
/// Original40dd0a..40df24 period controls; texture97 supplies both extents.
pub fn period_layout(bounds: [f32; 4], dimensions: [u32; 2]) -> [[f32; 4]; 3] {
    let width = dimensions[0] as f32;
    let height = dimensions[1] as f32;
    let y = bounds[1] + 45.;
    let left = bounds[0] + width;
    let right = bounds[2] - width - width - width;
    [
        [left, y, left + width, y + height],
        [right, y, right + width, y + height],
        [left, y, bounds[2] - width - width, y + height],
    ]
}
/// 410130's backing colour (80% opaque navy).
pub const PERIOD_BACKING_COLOR: u32 = 0xcc183088;
/// Original 410130: the translucent navy band behind the period caption. It
/// starts two units into the left arrow and ends five units into the right one.
pub fn period_backing(bounds: [f32; 4], dimensions: [u32; 2]) -> [f32; 4] {
    let width = dimensions[0] as f32;
    let height = dimensions[1] as f32;
    let top = bounds[1] + 47.;
    [
        width + bounds[0] + 2.,
        top,
        bounds[2] - width - width - width + 5.,
        height + top - 4.,
    ]
}
/// A live copy of the original runtime+4 financial prefixes. The simulation
/// remains the owner of the player and account records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub records: Vec<[u8; 440]>,
    pub current: Option<usize>,
    /// The current player's byte at original `+0x1bc`, just past the copied
    /// prefix: its zero-based roster slot, which the roster stores when it
    /// adds the player (0x48c5d0).
    pub current_roster_slot: Option<u8>,
}
impl Snapshot {
    pub fn from_runtime(
        manager: &crate::player_manager::Manager,
        accounts: &[crate::economy::PlayerAccount],
        current: u32,
    ) -> Result<Self, String> {
        if manager.players.len() != accounts.len() || accounts.len() > 6 {
            return Err("financial roster/account count mismatch".into());
        }
        let records = manager
            .players
            .iter()
            .zip(accounts)
            .map(|(player, account)| {
                let mut bytes = player.bytes.clone();
                account.write_runtime(&mut bytes)?;
                bytes
                    .get(4..444)
                    .ok_or("truncated financial runtime player")?
                    .try_into()
                    .map_err(|_| "financial player prefix length".into())
            })
            .collect::<Result<Vec<[u8; 440]>, String>>()?;
        let current_index = manager.players.iter().position(|p| p.reference == current);
        if current != 0 && current_index.is_none() {
            return Err("current financial player leaves roster".into());
        }
        let current_roster_slot = current_index
            .map(|index| {
                manager.players[index]
                    .bytes
                    .get(0x1bc)
                    .copied()
                    .ok_or("current player roster slot missing")
            })
            .transpose()?;
        Ok(Self {
            records,
            current: current_index,
            current_roster_slot,
        })
    }
}
pub struct State {
    /// Shared runtime+4 prefix, retained independently of scene save metadata.
    pub records: Vec<[u8; 440]>,
    pub current: Option<usize>,
    /// See [`Snapshot::current_roster_slot`].
    pub current_roster_slot: Option<u8>,
    pub fresh: bool,
    pub players: Vec<usize>,
    pub selected: usize,
    pub today: bool,
    pub scroll: usize,
    pub visible_rows: usize,
    pub rows: Vec<Row>,
}
impl State {
    pub fn new(players: &[[u8; 440]]) -> Result<Self, String> {
        let mut state = Self {
            records: players.to_vec(),
            current: None,
            current_roster_slot: None,
            fresh: false,
            players: players
                .iter()
                .enumerate()
                .filter_map(|(i, p)| (p[0xc] == 1).then_some(i))
                .collect(),
            selected: 0,
            today: true,
            scroll: 0,
            visible_rows: 19,
            rows: vec![],
        };
        state.refresh()?;
        Ok(state)
    }
    pub fn from_runtime(
        manager: &crate::player_manager::Manager,
        accounts: &[crate::economy::PlayerAccount],
        current: u32,
    ) -> Result<Self, String> {
        let snapshot = Snapshot::from_runtime(manager, accounts, current)?;
        let mut state = Self::new(&snapshot.records)?;
        state.fresh = true;
        state.current = snapshot.current;
        state.current_roster_slot = snapshot.current_roster_slot;
        if let Some(position) = state.players.iter().position(|p| Some(*p) == state.current) {
            state.selected = position;
            state.refresh()?;
        }
        Ok(state)
    }
    /// 0x411860 retains a page only while its marker matches the cached player.
    /// Return the next roster slot and whether selection/scroll can be retained.
    pub fn roster_selection(
        &self,
        records: &[[u8; 440]],
        current: Option<usize>,
    ) -> (Option<usize>, bool) {
        let selected_slot = self.players.get(self.selected).copied();
        // 0x411860 compares the selected page's marker with cached +b60.
        // A surviving player displaced to another page falls back to page zero.
        let active =
            |records: &[[u8; 440]]| records.iter().map(|p| p[0xc] == 1).collect::<Vec<_>>();
        let old_order = player_order(&active(&self.records), self.current);
        let order = player_order(&active(records), current);
        let retained = old_order
            .iter()
            .position(|p| Some(*p) == selected_slot)
            .and_then(|page| order.get(page).copied())
            .filter(|slot| Some(*slot) == selected_slot);
        (
            retained.or_else(|| order.first().copied()),
            retained.is_some(),
        )
    }
    /// Refresh 412810's report from a retained session without resetting the
    /// user's period, or selection/scroll while the page still matches its player.
    pub fn apply_snapshot(&mut self, snapshot: Snapshot) -> Result<bool, String> {
        if self.records == snapshot.records
            && self.current == snapshot.current
            && self.current_roster_slot == snapshot.current_roster_slot
        {
            return Ok(false);
        }
        let players = snapshot
            .records
            .iter()
            .enumerate()
            .filter_map(|(i, p)| (p[0xc] == 1).then_some(i))
            .collect::<Vec<_>>();
        let (selected_slot, retained) = self.roster_selection(&snapshot.records, snapshot.current);
        let selected = selected_slot
            .and_then(|slot| players.iter().position(|&p| p == slot))
            .unwrap_or(0);
        let rows = if let Some(&slot) = players.get(selected) {
            report(&snapshot.records[slot], self.today)?
        } else {
            Vec::new()
        };
        self.records = snapshot.records;
        self.current = snapshot.current;
        self.current_roster_slot = snapshot.current_roster_slot;
        self.players = players;
        self.selected = selected;
        self.rows = rows;
        self.scroll = if !retained {
            0
        } else {
            self.scroll.min(crate::frontend_list::rich_scroll_maximum(
                self.line_count(),
                self.visible_rows,
            ))
        };
        Ok(true)
    }
    pub fn set_visible_rows(&mut self, count: usize) {
        self.visible_rows = count;
        self.scroll = self.scroll.min(crate::frontend_list::rich_scroll_maximum(
            self.line_count(),
            count,
        ));
    }
    /// Number of list lines the report occupies (the scroll range's basis).
    pub fn line_count(&self) -> usize {
        self.rows.iter().filter(|row| row.style != 2).count()
    }
    pub fn refresh(&mut self) -> Result<(), String> {
        self.rows = if let Some(record) = self
            .players
            .get(self.selected)
            .and_then(|&index| self.records.get(index))
        {
            report(record, self.today)?
        } else {
            vec![]
        };
        // 0x412810 rebuilds the shared list without selecting its first row.
        self.scroll = self.scroll.min(crate::frontend_list::rich_scroll_maximum(
            self.line_count(),
            self.visible_rows,
        ));
        Ok(())
    }
    pub fn name(&self, alphabet: &[u8]) -> Result<Vec<u8>, String> {
        let text = if let Some(&index) = self.players.get(self.selected) {
            &self
                .records
                .get(index)
                .ok_or("financial player record missing")?[0x154..]
        } else {
            b"No active players".as_slice()
        };
        Ok(crate::prompt_format::map_text_lossy(text, alphabet))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn peer_names_all_bytes_lengths_and_controls_use_the_financial_title_alphabet() {
        let mut record = [0; 440];
        record[0xc] = 1;
        let mut state = State::new(&[record]).unwrap();
        for map in [(0..95).collect::<Vec<u8>>(), (0..224).collect()] {
            for name in crate::network::peer_text_test::cases() {
                let field = &mut state.records[0][0x154..];
                field.fill(0);
                let count = name.len().min(field.len());
                field[..count].copy_from_slice(&name[..count]);
                let expected = crate::prompt_format::map_text_lossy(field, &map);
                assert_eq!(state.name(&map).unwrap(), expected);
            }
        }
    }

    #[test]
    fn live_snapshot_preserves_selection_period_and_scroll() {
        fn record() -> [u8; 440] {
            let mut saved = [0; 440];
            saved[0xc] = 1;
            for bank in 0..2 {
                for offset in [
                    0x14, 0x18, 0x20, 0x24, 0x28, 0x2c, 0x30, 0x44, 0x4c, 0x54, 0x58, 0x5c, 0x60,
                    0x6c, 0x70, 0x74, 0x78, 0x7c, 0x80, 0x84, 0x88, 0x8c, 0x90, 0x94, 0x98, 0x9c,
                    0xa0, 0xa4,
                ] {
                    let at = offset - 4 + bank * 152;
                    saved[at..at + 4].copy_from_slice(&1f32.to_le_bytes());
                }
            }
            saved
        }
        let mut state = State::new(&[record(), record()]).unwrap();
        state.fresh = true;
        state.current = Some(0);
        state.selected = 1;
        state.today = false;
        state.refresh().unwrap();
        assert!(state.rows.len() > 20);
        state.scroll = 2;
        let mut records = vec![record(), record()];
        let prior_bank_amount = 0xa0 - 4 + 152;
        records[1][prior_bank_amount..prior_bank_amount + 4].copy_from_slice(&2f32.to_le_bytes());
        let snapshot = Snapshot {
            records,
            current: Some(0),
            current_roster_slot: Some(0),
        };
        assert!(state.apply_snapshot(snapshot.clone()).unwrap());
        assert_eq!(state.selected, 1);
        assert!(!state.today);
        assert_eq!(state.scroll, 2);
        assert!(
            state
                .rows
                .iter()
                .any(|r| r.label == 0x26 && r.amount == 2f32.to_bits())
        );
        assert!(!state.apply_snapshot(snapshot.clone()).unwrap());
        let mut eliminated = snapshot;
        eliminated.records[1][0xc] = 0;
        assert!(state.apply_snapshot(eliminated).unwrap());
        assert_eq!(state.players, vec![0]);
        assert_eq!(state.selected, 0);
        assert!(!state.today);
    }
    #[test]
    fn displaced_player_page_resets_to_current_first_page_and_keeps_period() {
        let mut records = vec![[0; 440]; 3];
        for (i, record) in records.iter_mut().enumerate() {
            record[0xc] = 1;
            record[0x9c..0xa0].copy_from_slice(&((i + 1) as f32).to_le_bytes());
        }
        for current in [0, 2] {
            let mut state = State::new(&records).unwrap();
            state.current = Some(current);
            state.selected = if current == 0 { 2 } else { 1 };
            state.today = false;
            state.refresh().unwrap();
            state.scroll = 2;
            let mut next = records.clone();
            next[if current == 0 { 1 } else { 0 }][0xc] = 0;
            state
                .apply_snapshot(Snapshot {
                    records: next.clone(),
                    current: Some(current),
                    current_roster_slot: Some(current as u8),
                })
                .unwrap();
            assert_eq!(state.players[state.selected], current);
            assert_eq!(state.rows, report(&next[current], false).unwrap());
            assert!(!state.today);
            assert_eq!(state.scroll, 0);
        }
        // A removal after the selected page leaves its identity in place.
        let mut state = State::new(&records).unwrap();
        state.current = Some(0);
        state.selected = 1;
        let mut next = records;
        next[2][0xc] = 0;
        state
            .apply_snapshot(Snapshot {
                records: next,
                current: Some(0),
                current_roster_slot: Some(0),
            })
            .unwrap();
        assert_eq!(state.players[state.selected], 1);
    }
    #[test]
    fn runtime_snapshot_uses_authoritative_account_without_mutating_identity() {
        let mut bytes = vec![0; 0x1c0];
        bytes[0x10] = 1;
        bytes[0x150..0x154].copy_from_slice(&4u32.to_le_bytes());
        bytes[0x158..0x15d].copy_from_slice(b"Human");
        let mut account = crate::economy::PlayerAccount::from_runtime(&bytes).unwrap();
        account.post(125., 35).unwrap();
        account.rotate_ledger();
        account.post(40., 35).unwrap();
        let original = bytes.clone();
        let manager = crate::player_manager::Manager {
            bytes: [0; 0x28],
            players: vec![crate::player_manager::Player {
                reference: 123,
                bytes,
                auxiliaries: vec![],
            }],
        };
        let mut state = State::from_runtime(&manager, &[account], 123).unwrap();
        assert_eq!(state.current, Some(0));
        assert_eq!(
            state.name(&(0..224).collect::<Vec<_>>()).unwrap(),
            b"Human".map(|b| b - 32)
        );
        assert_eq!(
            f32::from_le_bytes(state.records[0][..4].try_into().unwrap()),
            165.
        );
        assert!(
            state
                .rows
                .iter()
                .any(|r| r.label == 0x26 && r.amount == 40f32.to_bits())
        );
        state.today = false;
        state.refresh().unwrap();
        assert!(
            state
                .rows
                .iter()
                .any(|r| r.label == 0x26 && r.amount == 125f32.to_bits())
        );
        assert_eq!(manager.players[0].bytes, original);
    }
    #[test]
    fn finish_pair_rules_the_next_line_without_taking_one() {
        let row = |style, label| Row {
            style,
            label,
            amount: 0,
        };
        let rows = [
            row(1, 0x25),
            row(0, 0x26),
            row(2, 0),
            row(0, 0x3f),
            row(3, 0),
            row(1, 0x43),
            row(2, 0),
            row(0, 0x40),
        ];
        let lines = lines(&rows);
        assert_eq!(
            lines
                .iter()
                .map(|l| (l.row.label, l.rule))
                .collect::<Vec<_>>(),
            [
                (0x25, false),
                (0x26, false),
                (0x3f, true),
                (0, false),
                (0x43, false),
                (0x40, true)
            ]
        );
        let mut state = State::new(&[]).unwrap();
        state.rows = rows.to_vec();
        assert_eq!(state.line_count(), 6);
        state.scroll = 9;
        state.set_visible_rows(4);
        assert_eq!(state.scroll, 3);
    }
    #[test]
    fn period_backing_spans_the_caption_between_the_arrows() {
        // 410130 with a 16x16 arrow texture in a [30,40]-[190,320] window.
        let bounds = [30., 40., 190., 320.];
        assert_eq!(period_backing(bounds, [16, 16]), [48., 87., 147., 99.]);
        let [left, right, _] = period_layout(bounds, [16, 16]);
        assert_eq!([left[0], left[1], right[0]], [46., 85., 142.]);
    }
    #[test]
    #[ignore = "private original player button/order fixture"]
    fn matches_native_player_style() {
        let bytes = std::fs::read(crate::fixtures::path("NATIVE_PLAYER_STYLE")).unwrap();
        let exe = std::fs::read(crate::fixtures::path("EXE")).unwrap();
        let image = crate::pe::PeImage::parse(&exe).unwrap();
        let word_at = |a| u32::from_le_bytes(image.at(a, 4).unwrap().try_into().unwrap());
        assert_eq!(&bytes[..8], b"MTPLRSTY");
        let mut at = 8;
        fn word(b: &[u8], a: &mut usize) -> u32 {
            let v = u32::from_le_bytes(b[*a..*a + 4].try_into().unwrap());
            *a += 4;
            v
        }
        for _ in 0..word(&bytes, &mut at) {
            let active: [bool; 6] = std::array::from_fn(|_| word(&bytes, &mut at) == 1);
            let current = word(&bytes, &mut at) as i32;
            let order = player_order(&active, usize::try_from(current).ok());
            assert_eq!(order.len(), word(&bytes, &mut at) as usize);
            for slot in order {
                assert_eq!(slot, word(&bytes, &mut at) as usize);
                let character = word(&bytes, &mut at);
                let bounds = std::array::from_fn(|_| f32::from_bits(word(&bytes, &mut at)));
                let expected: [u32; 4] = std::array::from_fn(|_| word(&bytes, &mut at));
                assert_eq!(portrait_inset(bounds).unwrap().map(f32::to_bits), expected);
                let base = word_at(0x541b0c + character * 40);
                assert_eq!(
                    [
                        base,
                        base + 2,
                        base + 1,
                        base + 3,
                        word_at(0x541af8 + character * 40)
                    ],
                    std::array::from_fn(|_| word(&bytes, &mut at))
                );
            }
        }
        for _ in 0..word(&bytes, &mut at) {
            let bounds = std::array::from_fn(|_| f32::from_bits(word(&bytes, &mut at)));
            let dimensions = std::array::from_fn(|_| word(&bytes, &mut at));
            for actual in period_layout(bounds, dimensions) {
                let expected: [u32; 4] = std::array::from_fn(|_| word(&bytes, &mut at));
                assert_eq!(actual.map(f32::to_bits), expected);
            }
        }
        assert_eq!(at, bytes.len());
    }
    #[test]
    #[ignore = "requires original saved/synthetic financial report oracle"]
    fn matches_native_player_report() {
        let bytes = std::fs::read(crate::fixtures::path("NATIVE_PLAYER_REPORT")).unwrap();
        assert_eq!(&bytes[..8], b"MTPRPT01");
        let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let count = word(8);
        let mut at = 12;
        for case in 0..count {
            let player = bytes[at..at + 440].try_into().unwrap();
            at += 440;
            let mode = word(at);
            let count = word(at + 4);
            at += 8;
            let mut expected = vec![];
            for _ in 0..count {
                expected.push(Row {
                    style: word(at),
                    label: word(at + 4),
                    amount: word(at + 8),
                });
                at += 12;
            }
            assert_eq!(report(&player, mode == 1).unwrap(), expected, "case{case}");
        }
        assert_eq!(at, bytes.len());
    }
}
