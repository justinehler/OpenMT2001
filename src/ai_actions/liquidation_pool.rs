//! Original46a6f0/46a890 retained liquidation allocation lifecycle.
use crate::player_manager::{Player, put, word};
use std::{collections::BTreeMap, sync::Once};

/// Deliberate difference from the original, decided by the project owner.
///
/// The offer-history store 469850 has no row for "no partner". For category 42
/// its write at 4698af lands on this list's pointer (+13e8) and count (+13ec):
/// the offered amount's binary32 bits become the pointer and the history age
/// becomes the count. The original carries on until the AI next uses the list;
/// then 474f40 calls 46a6f0, which sorts through that pointer and faults
/// (observed in an original run). Here the write and its age draw stay, the
/// game continues, and each later use treats the list as empty: nothing is
/// built, sold or removed, and the three list words are left as they are. The
/// AI reset 466870, which also runs on a normal load, clears them.
///
/// Returns true, reporting the first occurrence, only for that state: a count
/// the age draw can produce (20 plus at most a byte), a "pointer" which reads
/// as a money amount (zero, or at least one in magnitude; allocation references
/// count up from 2000_0000, which are tiny fractions as binary32)
/// and no list row stored there. Other missing list rows remain errors.
pub fn lost_to_offer_history(player: &Player, records: &BTreeMap<u32, [u8; 12]>) -> bool {
    let base = word(&player.bytes, 0x13e8);
    let age = word(&player.bytes, 0x13ec);
    let amount = f32::from_bits(base);
    let lost = (20..=20 + u32::from(u8::MAX)).contains(&age)
        && amount.is_finite()
        && (amount == 0.0 || amount.abs() >= 1.0)
        && !records.contains_key(&base);
    if lost {
        static REPORTED: Once = Once::new();
        REPORTED.call_once(|| {
            eprintln!(
                "AI player {}'s sell list was overwritten by an offer-history entry with no \
                 partner (category 42; pointer 0x{base:08x}, count {age}). The original game \
                 crashes at the list's next use; continuing with the list treated as empty.",
                player.bytes[0x1bc]
            );
        });
    }
    lost
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    Allocate(usize),
    Release(u32),
}
fn rows(
    player: &Player,
    records: &BTreeMap<u32, [u8; 12]>,
    count: usize,
) -> Result<Vec<[u8; 12]>, String> {
    let base = word(&player.bytes, 0x13e8);
    (0..count)
        .map(|i| {
            records
                .get(&base.wrapping_add(i as u32 * 12))
                .copied()
                .ok_or("AI liquidation allocation truncated".into())
        })
        .collect()
}
pub fn sort(player: &Player, records: &mut BTreeMap<u32, [u8; 12]>) -> Result<(), String> {
    let count = word(&player.bytes, 0x13ec) as i32;
    if count <= 0 || lost_to_offer_history(player, records) {
        return Ok(());
    }
    let mut rows = rows(player, records, count as usize)?;
    crate::native_sort::sort(&mut rows, &|a, b| match (word(&a, 0) as i32)
        .cmp(&(word(&b, 0) as i32))
    {
        std::cmp::Ordering::Less => 1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => -1,
    });
    let base = word(&player.bytes, 0x13e8);
    for (i, row) in rows.into_iter().enumerate() {
        records.insert(base.wrapping_add(i as u32 * 12), row);
    }
    Ok(())
}
///Input is the original caller's stack descriptor, not an alias into the list.
pub fn append(
    player: &mut Player,
    proposal: Option<[u8; 12]>,
    records: &mut BTreeMap<u32, [u8; 12]>,
    mut call: impl FnMut(Call, &Player, &BTreeMap<u32, [u8; 12]>) -> Result<u32, String>,
) -> Result<(), String> {
    let Some(proposal) = proposal else {
        return Ok(());
    };
    if lost_to_offer_history(player, records) {
        return Ok(());
    }
    sort(player, records)?;
    let count = word(&player.bytes, 0x13ec) as i32;
    let capacity = word(&player.bytes, 0x13f0) as i32;
    let old = word(&player.bytes, 0x13e8);
    if count < 0 || capacity < 0 {
        return Err("negative native liquidation allocation size".into());
    }
    if count == 0 {
        let base = if old == 0 {
            let base = call(Call::Allocate(12), player, records)?;
            if base == 0 {
                return Err("native liquidation allocator returned null".into());
            }
            put(&mut player.bytes, 0x13e8, base);
            base
        } else {
            old
        };
        records.insert(base, proposal);
    } else if count < capacity {
        records.insert(old.wrapping_add(count as u32 * 12), proposal);
    } else {
        let new = call(Call::Allocate((count as usize + 1) * 12), player, records)?;
        if new == 0 {
            return Err("native liquidation allocator returned null".into());
        }
        let previous = rows(player, records, count as usize)?;
        for (i, row) in previous.into_iter().enumerate() {
            records.insert(new.wrapping_add(i as u32 * 12), row);
        }
        records.insert(new.wrapping_add(count as u32 * 12), proposal);
        call(Call::Release(old), player, records)?;
        for i in 0..capacity {
            records.remove(&old.wrapping_add(i as u32 * 12));
        }
        put(&mut player.bytes, 0x13e8, new);
    }
    let count = count.wrapping_add(1);
    put(&mut player.bytes, 0x13ec, count as u32);
    if count > capacity {
        put(&mut player.bytes, 0x13f0, count as u32);
    }
    Ok(())
}
pub fn clear(
    player: &mut Player,
    records: &mut BTreeMap<u32, [u8; 12]>,
    mut call: impl FnMut(Call, &Player, &BTreeMap<u32, [u8; 12]>) -> Result<u32, String>,
) -> Result<(), String> {
    let base = word(&player.bytes, 0x13e8);
    if base != 0 {
        call(Call::Release(base), player, records)?;
        for i in 0..word(&player.bytes, 0x13f0) {
            records.remove(&base.wrapping_add(i.wrapping_mul(12)));
        }
        put(&mut player.bytes, 0x13e8, 0);
    }
    put(&mut player.bytes, 0x13e8, 0);
    put(&mut player.bytes, 0x13ec, 0);
    put(&mut player.bytes, 0x13f0, 0);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Reader<'a>(&'a [u8]);
    impl<'a> Reader<'a> {
        fn take(&mut self, n: usize) -> &'a [u8] {
            let (a, b) = self.0.split_at(n);
            self.0 = b;
            a
        }
        fn word(&mut self) -> u32 {
            u32::from_le_bytes(self.take(4).try_into().unwrap())
        }
        fn blob(&mut self) -> &'a [u8] {
            let n = self.word() as usize;
            self.take(n)
        }
        fn snapshot(&mut self) -> (Vec<u8>, BTreeMap<u32, [u8; 12]>) {
            let p = self.blob().to_vec();
            let mut rows = BTreeMap::new();
            for _ in 0..self.word() {
                let a = self.word();
                for (i, b) in self.blob().as_chunks::<12>().0.iter().enumerate() {
                    rows.insert(a + i as u32 * 12, *b);
                }
            }
            (p, rows)
        }
    }
    #[test]
    #[ignore = "requires original allocation lifecycle observations"]
    fn matches_native_liquidation_pool() {
        let data = std::fs::read(crate::fixtures::path("NATIVE_AI_LIQUIDATION_POOL")).unwrap();
        let mut r = Reader(&data);
        assert_eq!(r.take(8), b"MTAILPL1");
        assert_eq!(r.word(), 0x37f);
        for i in 0..r.word() {
            let entry = r.word();
            let ptr = r.word();
            let mut player = Player {
                reference: 0x10010000,
                bytes: r.blob().to_vec(),
                auxiliaries: vec![],
            };
            let mut records: BTreeMap<u32, [u8; 12]> = r
                .blob()
                .as_chunks::<12>()
                .0
                .iter()
                .enumerate()
                .map(|(i, b)| (0x10030000 + i as u32 * 12, *b))
                .collect();
            let proposal = r.take(12).try_into().unwrap();
            let n = r.word();
            let mut traces = Vec::new();
            for _ in 0..n {
                let a = r.word();
                let arg = r.word();
                traces.push((a, arg, r.snapshot()));
            }
            let after = r.snapshot();
            let mut calls = 0;
            let mut callback = |c: Call, p: &Player, rows: &BTreeMap<u32, [u8; 12]>| {
                let (a, arg, (expected_p, expected_rows)) = &traces[calls];
                calls += 1;
                assert_eq!(
                    (
                        match c {
                            Call::Allocate(_) => 0x4e6350,
                            Call::Release(_) => 0x4e6060,
                        },
                        match c {
                            Call::Allocate(n) => n as u32,
                            Call::Release(a) => a,
                        }
                    ),
                    (*a, *arg),
                    "case{i} callback"
                );
                assert_eq!(&p.bytes, expected_p, "case{i} callback player");
                assert_eq!(rows, expected_rows, "case{i} callback rows");
                Ok(0x10040000)
            };
            if entry == 0x46a6f0 {
                append(
                    &mut player,
                    (ptr != 0).then_some(proposal),
                    &mut records,
                    &mut callback,
                )
                .unwrap();
            } else {
                clear(&mut player, &mut records, &mut callback).unwrap();
            }
            assert_eq!(calls, n as usize);
            assert_eq!(player.bytes, after.0, "case{i} player");
            assert_eq!(records, after.1, "case{i} rows");
        }
        assert!(r.0.is_empty());
    }

    fn row(score: u32, kind: u32, id: u32) -> [u8; 12] {
        let mut bytes = [0; 12];
        put(&mut bytes, 0, score);
        put(&mut bytes, 4, kind);
        put(&mut bytes, 8, id);
        bytes
    }

    #[test]
    fn sort_and_append_treat_offer_history_overwritten_list_as_empty() {
        let mut player = Player {
            reference: 0x1001_0000,
            bytes: vec![0; 0x1e50],
            auxiliaries: vec![],
        };
        player.bytes[0x1bc] = 2;
        put(&mut player.bytes, 0x13e8, 500.0f32.to_bits());
        put(&mut player.bytes, 0x13ec, 25);
        let before = player.bytes.clone();
        let mut records = BTreeMap::new();

        sort(&player, &mut records).unwrap();
        assert_eq!(player.bytes, before);
        assert!(records.is_empty());

        append(&mut player, Some(row(99, 1, 4)), &mut records, |_, _, _| {
            Err("unexpected allocation".into())
        })
        .unwrap();
        assert_eq!(player.bytes, before);
        assert!(records.is_empty());
    }

    #[test]
    fn sort_orders_real_allocated_list_by_descending_score() {
        let mut player = Player {
            reference: 0x1001_0000,
            bytes: vec![0; 0x1e50],
            auxiliaries: vec![],
        };
        let base = 0x2000_0000;
        put(&mut player.bytes, 0x13e8, base);
        put(&mut player.bytes, 0x13ec, 3);
        put(&mut player.bytes, 0x13f0, 3);
        let mut records = BTreeMap::from([
            (base, row(10, 1, 1)),
            (base + 12, row(30, 2, 2)),
            (base + 24, row(20, 1, 3)),
        ]);

        sort(&player, &mut records).unwrap();
        assert_eq!(
            [records[&base], records[&(base + 12)], records[&(base + 24)],],
            [row(30, 2, 2), row(20, 1, 3), row(10, 1, 1)]
        );
    }
}
