//! Original470af0 daily AI bookkeeping, including46afa0 and467190.
use crate::player_manager::{Player, put, word};
/// Midnight (0x47f630, 0x47f660) runs the daily pass only while the demand
/// cache is ready (0x801dec). A computer player reset clears that byte, and a
/// load resets every computer player after the cache is rebuilt, so in a loaded
/// game business ages, finance ages and notice cooldowns stay as they are.
pub fn midnight(
    demand_ready: u8,
    players: &mut [Player],
    ownership: &mut crate::ai_ownership::Storage,
) -> Result<(), String> {
    if demand_ready == 0 {
        return Ok(());
    }
    advance(players, ownership)
}
pub fn advance(
    players: &mut [Player],
    ownership: &mut crate::ai_ownership::Storage,
) -> Result<(), String> {
    for player in players {
        if player.bytes.len() < 0x158 || player.bytes[0x10] == 0 || word(&player.bytes, 0x154) != 1
        {
            continue;
        }
        if player.bytes.len() < 0x1e50 {
            return Err("daily AI allocation truncated".into());
        }
        let allocated = usize::from(u16::from_le_bytes(
            player.bytes[0xb46..0xb48].try_into().unwrap(),
        ));
        if allocated != 0 {
            let rows = ownership
                .lists
                .get_mut(&word(&player.bytes, 0xb3c))
                .ok_or("daily AI ownership allocation missing")?;
            for row in rows
                .get_mut(..allocated)
                .ok_or("daily AI ownership allocation truncated")?
            {
                let age = word(row, 8).wrapping_add(1);
                put(row, 8, age);
            }
        }
        let days = word(&player.bytes, 0xc98).wrapping_add(1);
        put(&mut player.bytes, 0xc98, days);
        //470b37 repeatedly reads the current outer player, not the inner-loop
        //peer. Its slot always equals ESI's slot, so the cd4 store is skipped.
        for id in 0..52 {
            let at = 0x1158 + id * 12;
            let age = word(&player.bytes, at);
            if age as i32 > 0 {
                put(&mut player.bytes, at, age.wrapping_sub(1));
            }
        }
    }
    Ok(())
}
#[test]
fn midnight_pass_waits_for_the_demand_cache() {
    let mut bytes = vec![0; 0x1e50];
    bytes[0x10] = 1;
    put(&mut bytes, 0x154, 1);
    put(&mut bytes, 0x1158, 5);
    let mut players = [Player {
        reference: 0x1000,
        bytes,
        auxiliaries: vec![],
    }];
    let mut ownership = crate::ai_ownership::Storage::default();
    let state = |players: &[Player]| {
        (
            word(&players[0].bytes, 0xc98),
            word(&players[0].bytes, 0x1158),
        )
    };
    midnight(0, &mut players, &mut ownership).unwrap();
    assert_eq!(state(&players), (0, 5));
    midnight(1, &mut players, &mut ownership).unwrap();
    assert_eq!(state(&players), (1, 4));
}
#[test]
#[ignore = "requires complete original470af0 daily observations"]
fn matches_native_daily() {
    let data = std::fs::read(crate::fixtures::path("NATIVE_AI_DAILY")).unwrap();
    assert_eq!(&data[..8], b"MTAIDAY1");
    assert_eq!(word(&data, 8), 0x37f);
    let mut at = 16;
    for case in 0..word(&data, 12) {
        let mut blobs = vec![];
        for _ in 0..4 {
            let n = word(&data, at) as usize;
            at += 4;
            blobs.push(&data[at..at + n]);
            at += n;
        }
        let mut players: Vec<_> = blobs[0]
            .as_chunks::<0x1e50>()
            .0
            .iter()
            .enumerate()
            .map(|(i, b)| Player {
                reference: 0x10010000 + i as u32 * 0x2000,
                bytes: b.to_vec(),
                auxiliaries: vec![],
            })
            .collect();
        let mut storage = crate::ai_ownership::Storage::default();
        for (i, b) in blobs[1].as_chunks::<{ 6 * 28 }>().0.iter().enumerate() {
            storage.lists.insert(
                0x10030000 + i as u32 * 0x1000,
                b.as_chunks::<28>().0.to_vec(),
            );
        }
        advance(&mut players, &mut storage).unwrap();
        for (i, (a, b)) in players
            .iter()
            .flat_map(|p| p.bytes.iter())
            .zip(blobs[2])
            .enumerate()
        {
            assert_eq!(a, b, "case{case} playerbyte{i:x}");
        }
        for (i, (a, b)) in storage
            .lists
            .values()
            .flatten()
            .flatten()
            .zip(blobs[3])
            .enumerate()
        {
            assert_eq!(a, b, "case{case} listbyte{i:x}");
        }
    }
    assert_eq!(at, data.len());
}
