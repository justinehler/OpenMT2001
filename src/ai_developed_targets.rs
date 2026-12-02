//! Original47aa90/46cce0 developed-property selection and474290 scoring.
use crate::{
    ai_strategy_queries as q,
    business_pool::BusinessCatalog,
    pe::PeImage,
    player_manager::{Player, put, word},
};
pub struct World<'a> {
    pub image: &'a PeImage<'a>,
    pub profiles: &'a [[u8; 0x650]],
    pub hour: i32,
    pub categories: &'a [[u8; 380]; 52],
    pub buildings: &'a [[u8; 916]],
    pub businesses: &'a [[u8; 544]],
    pub catalog: &'a BusinessCatalog,
    pub ownership: &'a crate::ai_ownership::Storage,
    /// Native business[-1] fields read by unchecked AI scans.
    pub removed_business: crate::business_pool::RemovedBusiness,
    pub residents: &'a crate::economy::ResidentAccounts,
    pub commodity_active: &'a [bool; 32],
}
fn catalog<'a>(kind: u32, w: &'a World<'_>) -> Result<&'a [u8; 116], String> {
    w.catalog
        .row(kind as usize)
        .ok_or_else(|| "AI developed-target business kind missing".into())
}
fn owned_rows<'a>(
    player: &Player,
    w: &'a World<'_>,
    allocated: bool,
) -> Result<&'a [[u8; 28]], String> {
    let at = if allocated { 0xb46 } else { 0xb44 };
    let count = u16::from_le_bytes(player.bytes[at..at + 2].try_into().unwrap()) as usize;
    if count == 0 {
        return Ok(&[]);
    }
    w.ownership
        .lists
        .get(&word(&player.bytes, 0xb3c))
        .and_then(|v| v.get(..count))
        .ok_or_else(|| "AI developed-target ownership allocation missing".into())
}
fn group_owned(player: &Player, id: u32, w: &World<'_>) -> Result<i32, String> {
    let group = q::category_district(w.image, id)?;
    q::owned_in_group(player, &q::group(w.image, u32::from(group))?, |c| {
        q::category_owner(c, w.categories, w.buildings)
    })
}
///46bef0 changes the target temporarily; the probed business kind remains.
pub fn probe(
    player: &mut Player,
    category: u32,
    kind: u32,
    mut plan: impl FnMut(&mut Player, &mut [u32; 2]) -> Result<bool, String>,
) -> Result<bool, String> {
    let old = word(&player.bytes, 0xb68);
    put(&mut player.bytes, 0xb68, category);
    put(&mut player.bytes, 0xb90, kind);
    let result = plan(player, &mut [u32::MAX; 2])?;
    put(&mut player.bytes, 0xb68, old);
    Ok(result)
}
///474210 scans active-count rows, without inspecting each row's active byte.
pub fn owned_kind(player: &Player, kind: u32, w: &World<'_>) -> Result<i32, String> {
    let mut n = 0i32;
    for row in owned_rows(player, w, false)? {
        let id = word(row, 4);
        // 474210 scans physical rows without checking their active byte.
        // Cleared rows still read the adjacent timetable word, rather than
        // contributing an invented bakery (catalog 0) to the count.
        let row_kind = if id == u32::MAX {
            w.removed_business.kind
        } else {
            let business = w
                .businesses
                .get(id as usize)
                .ok_or("AI owned-kind business missing")?;
            word(business, 4)
        };
        if row_kind == kind {
            n = n.wrapping_add(1);
        }
    }
    Ok(n)
}
///46b2e0 scans the allocated-count prefix and filters its active bytes.
pub fn category_businesses(
    player: &Player,
    id: u32,
    w: &World<'_>,
    rows: &mut [i32; 24],
    count: &mut i32,
) -> Result<(), String> {
    *count = 0;
    for row in owned_rows(player, w, true)? {
        if row[0] == 0 {
            continue;
        }
        let business = word(row, 4);
        let b = w
            .businesses
            .get(business as usize)
            .ok_or("AI target business missing")?;
        let building = i16::from_le_bytes(b[8..10].try_into().unwrap());
        let category = if building == -1 {
            -1
        } else {
            let b = w
                .buildings
                .get(building as usize)
                .ok_or("AI target building missing")?;
            let reference = word(b, 0x40);
            let offset = reference
                .checked_sub(0x617628)
                .ok_or("AI target category reference before pool")?;
            if offset % 380 != 0 {
                return Err("AI target category reference unaligned".into());
            }
            let c = w
                .categories
                .get(offset as usize / 380)
                .ok_or("AI target category reference leaves pool")?;
            i16::from_le_bytes(c[..2].try_into().unwrap())
        };
        if i32::from(category) == id as i32 {
            *rows
                .get_mut(*count as usize)
                .ok_or("AI target native24row output overflow")? = business as i32;
            *count += 1;
        }
    }
    Ok(())
}
///474610 ground-area contribution for same-owner businesses in the time class.
pub fn owned_area(player: &Player, id: usize, mode: i32, w: &World<'_>) -> Result<i32, String> {
    let mut area = 0i32;
    q::visit_chain(&w.categories[id], w.buildings, |b| {
        let index = word(b, 0x1c) as i32;
        if index < 0 {
            return Ok(());
        }
        let business = w
            .businesses
            .get(index as usize)
            .ok_or("AI owned area business missing")?;
        if i32::from(business[10] as i8) != i32::from(player.bytes[0x1bc]) + 1 {
            return Ok(());
        }
        let day = catalog(word(business, 4), w)?[0x5c]
            < crate::gameplay_values::ai_weights::DEVELOPED_TARGETS.day_open_hour_cutoff;
        if (mode == 0 && day) || (mode == 1 && !day) || mode == 2 {
            area = area.wrapping_add(
                (i32::from(b[7]) - i32::from(b[5]) + 1)
                    .wrapping_mul(i32::from(b[6]) - i32::from(b[4]) + 1),
            );
        }
        Ok(())
    })?;
    Ok(area)
}
///474290 includes planning side effects and the original final poll of45.
pub fn score(
    player: &mut Player,
    id: usize,
    mode: i32,
    w: &World<'_>,
    mut plan: impl FnMut(&mut Player, &mut [u32; 2]) -> Result<bool, String>,
) -> Result<i32, String> {
    let category = w
        .categories
        .get(id)
        .ok_or("AI developed score category missing")?;
    if category[5] != 0 && player.bytes[0x178 + id] == 0 {
        return Ok(0);
    }
    let state = word(category, 0x78);
    if state != 2 && (state != 1 || player.bytes[0x178 + id] == 0) {
        return Ok(0);
    }
    use crate::gameplay_values::ai_weights::DEVELOPED_TARGETS as W;
    let (mut result, mut possible) = (0i32, 0i32);
    for kind in 0..45u32 {
        if kind == 44 || catalog(kind, w)?[0x30] == 0 || !probe(player, id as u32, kind, &mut plan)?
        {
            continue;
        }
        possible += 1;
        let (mut count, mut last) = (0, -1i32);
        q::visit_chain(category, w.buildings, |b| {
            let index = word(b, 0x1c) as i32;
            if index >= 0
                && word(
                    w.businesses
                        .get(index as usize)
                        .ok_or("AI score business missing")?,
                    4,
                ) == kind
            {
                count += 1;
                last = index;
            }
            Ok(())
        })?;
        let owned = owned_kind(player, kind, w)?;
        if count == 0 {
            result = result.wrapping_add(
                (i32::from(catalog(kind, w)?[0x4c]) - owned + W.demand_offset)
                    .wrapping_mul(W.empty_slot_weight),
            );
        } else if count == 1 {
            let b = &w.businesses[last as usize];
            let kind = word(b, 4);
            let owned = owned_kind(player, kind, w)?;
            let owner = b[10] as i8;
            let factor = if owner == 0 {
                W.city_competitor_weight
            } else if i32::from(owner) != i32::from(player.bytes[0x1bc]) + 1 {
                W.rival_competitor_weight
            } else {
                0
            };
            result = result.wrapping_add(
                (i32::from(catalog(kind, w)?[0x4c]) - owned + W.demand_offset).wrapping_mul(factor),
            );
        }
    }
    if possible <= 0 {
        return Ok(result);
    }
    let group = group_owned(player, id as u32, w)?;
    if player.bytes[0x178 + id] != 0 {
        result = result.wrapping_add(W.owned_block_bonus);
        if group > 1 {
            result = result.wrapping_add(
                group
                    .wrapping_mul(W.group_peer_bonus)
                    .wrapping_sub(W.group_peer_bonus),
            );
        }
    } else if group > 0 {
        result = result.wrapping_add(group.wrapping_mul(W.group_peer_bonus));
    }
    let (mut matching, mut opposite) = (0i32, 0i32);
    q::visit_chain(category, w.buildings, |b| {
        let index = word(b, 0x1c) as i32;
        if index >= 0 {
            let row = w
                .businesses
                .get(index as usize)
                .ok_or("AI score time-class business missing")?;
            let day = catalog(word(row, 4), w)?[0x5c] < W.day_open_hour_cutoff;
            if (mode == 0 && day) || (mode == 1 && !day) {
                matching += 1;
            } else {
                opposite += 1;
            }
        }
        Ok(())
    })?;
    result = result.wrapping_add(
        matching
            .wrapping_mul(W.matching_time_weight)
            .wrapping_add(opposite)
            .wrapping_mul(W.time_class_scale),
    );
    crate::consumer_poll::start(
        player,
        45,
        w.categories,
        w.buildings,
        w.businesses,
        w.residents,
        w.commodity_active,
    )?;
    crate::consumer_poll::stop(player);
    let polled = u16::from_le_bytes(player.bytes[0x20a..0x20c].try_into().unwrap());
    crate::consumer_poll::clear(player);
    Ok(result.wrapping_add(i32::from(polled)))
}
///46cce0. The maximum score is calculated but never used to filter the output.
pub fn fill(
    player: &mut Player,
    w: &World<'_>,
    rows: &mut [i32; 52],
    count: &mut i32,
    mut plan: impl FnMut(&mut Player, &mut [u32; 2]) -> Result<bool, String>,
) -> Result<bool, String> {
    *count = 0;
    let windows = crate::ai_selection::windows(player, w.profiles, w.hour)?;
    let profile =
        crate::ai_profiles::from_character(w.profiles, word(&player.bytes, 0x150) as usize)
            .ok_or("AI developed profile missing")?;
    let threshold = i32::from(
        *profile
            .get(0x5c8 + word(&player.bytes, 0x13f4) as usize * 36)
            .ok_or("AI developed difficulty missing")?,
    );
    let mode = if windows.0 {
        0
    } else if windows.1 {
        1
    } else {
        threshold
    };
    let mut best = 0i32;
    let mut businesses = [-1i32; 24];
    let mut business_count = 0;
    for id in 0..52 {
        if crate::ai_targets::undevelopable(w.image, id as u32)?
            || crate::ai_targets::allowed(player, id as u32)
        {
            continue;
        }
        if matches!(mode, 0 | 1) {
            let gate = crate::ai_candidate_queries::window_gate(
                true,
                &w.categories[id],
                w.buildings,
                w.businesses,
                w.catalog,
                w.image,
            )?;
            if (mode == 0 && !gate) || (mode == 1 && gate) {
                continue;
            }
        }
        let row = &w.categories[id];
        if word(row, 0x78) != 2 && player.bytes[0x178 + id] == 0 {
            continue;
        }
        category_businesses(player, id as u32, w, &mut businesses, &mut business_count)?;
        if score(player, id, mode, w, &mut plan)? > 0 {
            if player.bytes[0x178 + id] == 0 && business_count <= 0 {
                continue;
            }
            use crate::gameplay_values::ai_weights::DEVELOPED_TARGETS as W;
            let mut value = business_count.wrapping_mul(W.fill_business_weight);
            let area = owned_area(player, id, mode, w)?;
            if area > 0 {
                value = value.wrapping_add(area.wrapping_mul(W.fill_area_weight));
            }
            if player.bytes[0x178 + id] != 0 {
                value = value.wrapping_add(W.fill_ownership_delta);
            } else if row[5] != 0 {
                value = value.wrapping_sub(W.fill_ownership_delta);
            }
            let group = group_owned(player, id as u32, w)?;
            if group > 0 {
                value = value.wrapping_add(group.wrapping_mul(W.fill_group_weight));
            }
            if value > threshold && value > best {
                best = value;
            }
        }
        if business_count > 0 {
            rows[*count as usize] = id as i32;
            *count += 1;
        }
    }
    Ok(*count > 0)
}
pub fn select(
    player: &mut Player,
    w: &World<'_>,
    plan: impl FnMut(&mut Player, &mut [u32; 2]) -> Result<bool, String>,
) -> Result<bool, String> {
    let mut rows = [-1; 52];
    let mut count = 0;
    if !fill(player, w, &mut rows, &mut count, plan)? {
        return Ok(false);
    }
    for &id in rows[..count as usize].iter().rev() {
        if id <= -1 {
            continue;
        }
        let c = &w.categories[id as usize];
        let day = crate::ai_candidate_queries::window_gate(
            true,
            c,
            w.buildings,
            w.businesses,
            w.catalog,
            w.image,
        )? && crate::ai_selection::windows(player, w.profiles, w.hour)?.0;
        if day
            || (crate::ai_candidate_queries::window_gate(
                false,
                c,
                w.buildings,
                w.businesses,
                w.catalog,
                w.image,
            )? && crate::ai_selection::windows(player, w.profiles, w.hour)?.1)
        {
            put(&mut player.bytes, 0xb54, 0);
            put(&mut player.bytes, 0xb68, id as u32);
            put(&mut player.bytes, 0xb64, 4);
            return Ok(true);
        }
    }
    Ok(false)
}

#[test]
#[ignore = "requires original developed-target observations"]
fn matches_native_developed_targets() {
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
    }
    fn rows<const N: usize>(b: &[u8]) -> Vec<[u8; N]> {
        b.chunks_exact(N).map(|r| r.try_into().unwrap()).collect()
    }
    let data = std::fs::read(crate::fixtures::path("NATIVE_AI_DEVELOPED_TARGETS")).unwrap();
    let exe = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let image = PeImage::parse(&exe).unwrap();
    let mut r = Reader(&data);
    assert_eq!(r.take(8), b"MTDEVT01");
    assert_eq!(r.word(), 0x37f);
    for case in 0..r.word() {
        let h: [u32; 5] = std::array::from_fn(|_| r.word());
        let b: Vec<_> = (0..8).map(|_| r.blob()).collect();
        let after = r.blob();
        let out = r.blob();
        let mut trace = vec![];
        for _ in 0..h[4] {
            let header: [u32; 3] = std::array::from_fn(|_| r.word());
            trace.push((header, r.blob(), r.blob()));
        }
        let mut player = Player {
            reference: 0x10010000,
            bytes: b[0].to_vec(),
            auxiliaries: vec![],
        };
        let profiles = rows::<0x650>(b[1]);
        let categories = rows::<380>(b[2]);
        let buildings = rows::<916>(b[3]);
        let businesses = rows::<544>(b[4]);
        let catalog = BusinessCatalog::from_rows(rows::<116>(b[5]).try_into().unwrap());
        let mut ownership = crate::ai_ownership::Storage::default();
        ownership.lists.insert(0x10020000, rows::<28>(b[6]));
        let residents = crate::economy::ResidentAccounts {
            active_count: 0,
            nodes: vec![],
            accounts: vec![],
        };
        let w = World {
            image: &image,
            profiles: &profiles,
            hour: h[2] as i32,
            categories: categories.as_slice().try_into().unwrap(),
            buildings: &buildings,
            businesses: &businesses,
            catalog: &catalog,
            ownership: &ownership,
            // This isolated native capture starts with zeroed timetable storage.
            removed_business: Default::default(),
            residents: &residents,
            commodity_active: &[false; 32],
        };
        let mut cursor = 0;
        let mut plan = |p: &mut Player, outputs: &mut [u32; 2]| {
            let (header, before, after) = &trace[cursor];
            cursor += 1;
            assert_eq!(p.bytes, *before, "case{case} planning player");
            assert_eq!(
                *outputs,
                [header[1], header[2]],
                "case{case} planning outputs"
            );
            *outputs = [1, 71];
            p.bytes.copy_from_slice(after);
            Ok(header[0] != 0)
        };
        let mut output_rows: [i32; 52] = std::array::from_fn(|i| word(b[7], i * 4) as i32);
        let mut count = word(b[7], 208) as i32;
        let result = match h[1] {
            0x47aa90 => u32::from(select(&mut player, &w, &mut plan).unwrap()),
            0x46cce0 => {
                u32::from(fill(&mut player, &w, &mut output_rows, &mut count, &mut plan).unwrap())
            }
            0x474290 => score(&mut player, 4, (h[0] % 3) as i32, &w, &mut plan).unwrap() as u32,
            0x474610 => owned_area(&player, 4, (h[0] % 3) as i32, &w).unwrap() as u32,
            0x474210 => owned_kind(&player, h[0] % 5, &w).unwrap() as u32,
            0x46b2e0 => {
                let mut entries = output_rows[..24].try_into().unwrap();
                category_businesses(&player, 4, &w, &mut entries, &mut count).unwrap();
                output_rows[..24].copy_from_slice(&entries);
                0
            }
            0x46bef0 => u32::from(probe(&mut player, 4, h[0] % 5, &mut plan).unwrap()),
            _ => panic!("unknown target entry"),
        };
        assert_eq!(result, h[3], "case{case} seed{} entry{:x}", h[0], h[1]);
        assert_eq!(player.bytes, after, "case{case} fullplayer");
        assert_eq!(cursor, trace.len(), "case{case} trace");
        let mut result_out = Vec::new();
        for v in output_rows.into_iter().chain([count]) {
            result_out.extend_from_slice(&v.to_le_bytes());
        }
        assert_eq!(result_out, out, "case{case} outputrows");
    }
    assert!(r.0.is_empty());
}

#[test]
fn cleared_ownership_rows_use_the_adjacent_timetable_kind() {
    // A PE header is enough: counting owned kinds does not read image data.
    let mut bytes = [0u8; 128];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 64);
    bytes[64..68].copy_from_slice(b"PE\0\0");
    bytes[68..70].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[84..86].copy_from_slice(&32u16.to_le_bytes());
    bytes[88..90].copy_from_slice(&0x10bu16.to_le_bytes());
    let image = PeImage::parse(&bytes).unwrap();
    let mut player = Player {
        reference: 1,
        bytes: vec![0; 0x1e50],
        auxiliaries: vec![],
    };
    put(&mut player.bytes, 0xb3c, 2);
    player.bytes[0xb44..0xb46].copy_from_slice(&3u16.to_le_bytes());
    player.bytes[0xb46..0xb48].copy_from_slice(&4u16.to_le_bytes());
    let mut rows = vec![[0; 28]; 4];
    for (row, id) in rows.iter_mut().zip([0, u32::MAX, 1, 0]) {
        put(row, 4, id);
    }
    rows[0][0] = 1;
    rows[3][0] = 1;
    let mut ownership = crate::ai_ownership::Storage::default();
    ownership.lists.insert(2, rows);
    let mut businesses = [[0; 544]; 2];
    put(&mut businesses[1], 4, 3);
    let catalog = BusinessCatalog::from_rows([[0; 116]; 45]);
    let residents = crate::economy::ResidentAccounts {
        active_count: 0,
        nodes: vec![],
        accounts: vec![],
    };
    let timetables = crate::resident::Timetables::from_timetable("").unwrap();
    let mut world = World {
        image: &image,
        profiles: &[],
        hour: 16,
        categories: &[[0; 380]; 52],
        buildings: &[],
        businesses: &businesses,
        catalog: &catalog,
        ownership: &ownership,
        removed_business: crate::business_pool::RemovedBusiness::from_live(&timetables, 0),
        residents: &residents,
        commodity_active: &[false; 32],
    };
    // The physical prefix includes the cleared row and the inactive kind-3
    // row, but excludes the active bakery beyond the count. The cleared row
    // must not invent a second bakery and add 10 to its liquidation score.
    assert_eq!(owned_kind(&player, 0, &world).unwrap(), 1);
    assert_eq!(owned_kind(&player, 3, &world).unwrap(), 1);

    // Bind the exact adjacent cell through the same parameter parser as a
    // live city. The next hour is the building word, not this kind word.
    let timetables = crate::resident::Timetables::from_timetable(
        "Timetable 94 HOUR15 SLEEP\nTimetable 94 HOUR16 MAIN_SHOPPING",
    )
    .unwrap();
    world.removed_business = crate::business_pool::RemovedBusiness::from_live(&timetables, 0);
    assert_eq!(owned_kind(&player, 0, &world).unwrap(), 2);
    assert_eq!(owned_kind(&player, 3, &world).unwrap(), 1);
}

#[test]
fn developed_target_score_uses_gameplay_value_weights() {
    use crate::gameplay_values::ai_weights::DEVELOPED_TARGETS as W;

    let mut bytes = vec![0u8; 0x150000];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&32u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    put(&mut bytes, 0xb4, 0x400000);
    put(&mut bytes, 0xc8, 0x14f000);
    put(&mut bytes, 0xcc, 0x1000);
    // Group 0 contains categories 0 and 1 (at VA 0x5397ac).
    let group_off = 0x5397acusize - 0x400000 + 0x1000;
    put(&mut bytes, group_off, 0);
    put(&mut bytes, group_off + 4, 1);
    put(&mut bytes, group_off + 8, u32::MAX);
    put(&mut bytes, group_off + 12, u32::MAX);
    let data = crate::game_data::testing::authored_ai(&bytes).unwrap();
    let image = PeImage::with_game_data(&bytes, &data).unwrap();

    let mut player = Player {
        reference: 1,
        bytes: vec![0; 0x1e50],
        auxiliaries: vec![],
    };
    player.bytes[0x1bc] = 0;
    player.bytes[0x178] = 1; // owns category 0
    let mut categories = [[0u8; 380]; 52];
    put(&mut categories[0], 0x78, 2); // state == 2
    categories[0][5] = 1; // owner = player 0 (+1)
    categories[1][5] = 1; // owns second block in group 0 => group_owned == 2
    // Link one building in category 0 with a daytime business of kind 1 owned by city (owner 0)
    put(&mut categories[0], 0x15c, 0x591318);
    let mut buildings = vec![[0u8; 916]; 600];
    put(&mut buildings[0], 0x1c, 0); // business 0
    put(&mut buildings[0], 0x35c, 0); // end of chain
    let mut businesses = vec![[0u8; 544]; 1];
    put(&mut businesses[0], 4, 1); // kind 1
    businesses[0][10] = 0; // city owner
    let mut catalog_rows = [[0u8; 116]; 45];
    catalog_rows[0][0x30] = 1; // active
    catalog_rows[0][0x4c] = 4; // priority 4
    catalog_rows[1][0x30] = 1;
    catalog_rows[1][0x4c] = 2;
    catalog_rows[1][0x5c] = W.day_open_hour_cutoff - 1; // daytime
    let catalog = BusinessCatalog::from_rows(catalog_rows);
    let ownership = crate::ai_ownership::Storage::default();
    let residents = crate::economy::ResidentAccounts {
        active_count: 0,
        nodes: vec![],
        accounts: vec![],
    };
    let world = World {
        image: &image,
        profiles: &[],
        hour: 12,
        categories: &categories,
        buildings: &buildings,
        businesses: &businesses,
        catalog: &catalog,
        ownership: &ownership,
        removed_business: Default::default(),
        residents: &residents,
        commodity_active: &[false; 32],
    };
    let got = score(&mut player, 0, 0, &world, |_, _| Ok(true)).unwrap();
    let expected = (4 + W.demand_offset) * W.empty_slot_weight
        + (2 + W.demand_offset) * W.city_competitor_weight
        + W.owned_block_bonus
        + (2 * W.group_peer_bonus - W.group_peer_bonus)
        + W.matching_time_weight * W.time_class_scale;
    assert_eq!(got, expected);
}
