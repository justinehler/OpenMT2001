//! Original46f500..4701d3 card-target selection, including50fab1 candidate sort.
use super::ai::Choice;
use crate::{
    business_pool::BusinessCatalog,
    pe::PeImage,
    player_manager::{Player, put, word},
    x87::Sum,
};

pub struct World<'a> {
    pub buildings: &'a [[u8; 0x394]],
    pub businesses: &'a [[u8; 544]],
    pub categories: &'a [[u8; 0x17c]],
    pub catalog: &'a BusinessCatalog,
    pub products: &'a [[[u32; 2]; 6]; 45],
    pub commodities: &'a [[u8; 0x1c]; 32],
    /// Live telecom, gas, water, electricity enable bytes.
    pub utilities: [u8; 4],
    pub hour: i32,
    pub tick: u32,
    /// Original signed word at7a3f90, read when no candidate was accepted.
    /// Bind it with [`unselected_building`].
    pub unselected_building: i16,
}

/// The building 0x46f610 reports when the row it picked holds no candidate.
///
/// The selector fills 100 rows with all-ones padding, records successive
/// record-breaking businesses, sorts all 100 rows and then picks one of the
/// top `min(retained, 3)`. NaN padding compares equal, so the sort can leave a
/// padding row on top, and with nothing retained only padding is left. A
/// padding row names business index -1, whose building field is the i16 at
/// 0x7a3f90 (pool 0x7a41a8, stride 0x220, +8). That word is the low half of
/// resident timetable row 94, hour 16 (table 0x7a1c10, 24 i32 cells per row).
/// Startup resets the table to -1 (0x4605d0) before it reads timetable.prm,
/// and the shipped file never binds row 94, so the selector reports no target
/// and the AI keeps holding its card.
pub fn unselected_building(timetables: &crate::resident::Timetables) -> i16 {
    timetables.action(94, 16).unwrap_or(-1) as i16
}
fn short(bytes: &[u8], at: usize) -> i32 {
    i32::from(i16::from_le_bytes(bytes[at..at + 2].try_into().unwrap()))
}
fn float(bytes: &[u8], at: usize) -> f32 {
    f32::from_bits(word(bytes, at))
}
fn ext(v: f32) -> Result<Sum, String> {
    Ok(Sum::from_f32(v)?)
}
fn greater(v: Sum, b: f32) -> Result<bool, String> {
    Ok(!b.is_nan() && v.compare(ext(b)?).is_gt())
}
fn prior(b: &[u8]) -> f32 {
    float(b, 0x58 + 4 * ((usize::from(b[0x209]) + 3) % 4))
}
pub(super) fn blocked(category: usize, image: &PeImage<'_>) -> Result<Option<bool>, String> {
    let Ok(product) = image
        .game_data()?
        .get(crate::game_data::cards::CATEGORY_SELECTION)
    else {
        return Ok(None);
    };
    product
        .blocked
        .get(category)
        .copied()
        .map(Some)
        .ok_or_else(|| "card selection category outside catalog".into())
}
impl World<'_> {
    fn chain(&self, category: usize) -> Result<Vec<(usize, usize)>, String> {
        let c = self
            .categories
            .get(category)
            .ok_or("card selection category outside pool")?;
        let mut reference = word(c, 0x15c);
        let mut result = vec![];
        let mut visited = 0;
        while reference != 0 {
            let offset = reference.wrapping_sub(0x591318);
            if !offset.is_multiple_of(0x394) {
                return Err("card selection building unaligned".into());
            }
            let at = (offset / 0x394) as usize;
            let b = self
                .buildings
                .get(at)
                .ok_or("card selection building outside pool")?;
            let business = word(b, 0x1c) as i32;
            if business > -1 {
                if business as usize >= self.businesses.len() {
                    return Err("card selection business outside pool".into());
                }
                result.push((at, business as usize));
            }
            reference = word(b, 0x44);
            visited += 1;
            if visited > self.buildings.len() {
                return Err("card selection building cycle".into());
            }
        }
        Ok(result)
    }
    fn volume(&self, b: &[u8]) -> Result<i32, String> {
        let b = self
            .buildings
            .get(short(b, 8) as usize)
            .ok_or("card stock building outside pool")?;
        Ok((i32::from(b[7]) - i32::from(b[5]) + 1)
            .wrapping_mul(i32::from(b[6]) - i32::from(b[4]) + 1)
            .wrapping_mul(i32::from(b[8])))
    }
    fn stock(&self, b: &[u8]) -> Result<Sum, String> {
        let kind = word(b, 4) as usize;
        let info = self
            .catalog
            .row(kind)
            .ok_or("card stock catalog unresolved")?;
        let rows = self
            .products
            .get(kind)
            .ok_or("card stock products unresolved")?;
        let count = usize::from(info[0x4c]);
        if count > 6 {
            return Err("card stock count exceeds catalog".into());
        }
        let mut units = Sum::from_i32(self.volume(b)?);
        units.mul_f32(float(info, 0x58))?;
        let units = units.ftol_low_word();
        let mut sum = Sum::default();
        for row in &rows[..count] {
            sum.add(ext(f32::from_bits(row[1]))?);
        }
        if sum.compare(Sum::default()).is_eq() {
            return Ok(Sum::default());
        }
        let mut scale = Sum::from_i32(1);
        scale.div(sum)?;
        scale.mul(Sum::from_i32(units));
        let mut total = Sum::default();
        for row in &rows[..count] {
            let c = self
                .commodities
                .get(row[0] as usize)
                .ok_or("card stock commodity outside catalog")?;
            let mut value = ext(float(c, 0x14))?;
            value.mul_f32(f32::from_bits(row[1]))?;
            value.mul(scale);
            total.add(value);
        }
        Ok(total)
    }
    fn utility_cost(&self, p: &Player, b: &[u8]) -> Result<f32, String> {
        let info = self
            .catalog
            .row(word(b, 4) as usize)
            .ok_or("card utility catalog unresolved")?;
        let volume = Sum::from_i32(self.volume(b)?).to_f32();
        let mut parts = [Sum::default(); 4];
        for (i, category) in crate::gameplay_values::board_blocks::UTILITY_BLOCKS
            .into_iter()
            .enumerate()
        {
            if p.bytes[0x178 + category] == 0 && self.utilities[i] != 0 {
                parts[i] = ext(volume)?;
                parts[i].mul_f32(float(info, 0x60 + 4 * i))?;
                if i < 3 {
                    parts[i] = ext(parts[i].to_f32())?;
                }
            }
        }
        let mut sum = parts[3];
        for i in [2, 1, 0] {
            sum.add(parts[i]);
        }
        Ok(sum.to_f32())
    }
    fn group(&self, category: usize, image: &PeImage<'_>) -> Result<Vec<usize>, String> {
        let district = crate::ai_strategy_queries::category_district(image, category as u32)?;
        let mut group = vec![];
        for id in crate::ai_strategy_queries::group(image, u32::from(district))? {
            if id != -1 {
                if id < 0 || id as usize >= self.categories.len() {
                    return Err("card monopoly category outside pool".into());
                }
                group.push(id as usize);
            }
        }
        Ok(group)
    }
    fn monopoly(&self, category: usize, image: &PeImage<'_>) -> Result<bool, String> {
        let owner = self.categories[category][5];
        if owner == 0 {
            return Ok(false);
        }
        Ok(self
            .group(category, image)?
            .into_iter()
            .all(|i| self.categories[i][5] == owner))
    }
    fn rent_age(&self, building: usize, image: &PeImage<'_>) -> Result<i32, String> {
        crate::business_report::rent_age(
            building,
            self.buildings,
            self.businesses,
            self.categories,
            self.tick,
            image,
        )
    }
}
/// The comparator intentionally treats any NaN as equal. All50/100 slots,
/// including untouchedFFFFFFFF padding, participate in the original quicksort.
fn compare(a: [u32; 2], b: [u32; 2]) -> i32 {
    let (a, b) = (f32::from_bits(a[1]), f32::from_bits(b[1]));
    if b > a {
        1
    } else if b < a {
        -1
    } else {
        0
    }
}
fn sort(rows: &mut [[u32; 2]]) {
    crate::native_sort::sort(rows, &compare);
}

fn finish(
    rows: &[[u32; 2]],
    cursor: usize,
    p: &mut Player,
    world: &World<'_>,
    out: &mut Choice,
) -> Result<(), String> {
    let selected = if cursor == 0 {
        u32::MAX
    } else {
        let random = if cursor >= 2 {
            let state = word(&p.bytes, 0x224)
                .wrapping_mul(word(&p.bytes, 0x228))
                .wrapping_add(word(&p.bytes, 0x22c));
            put(&mut p.bytes, 0x224, state);
            (((state >> 16) & 0x7fff) % cursor.min(3) as u32) as usize
        } else {
            0
        };
        // FLD/FSTP quiets the signaling all-ones padding if it reaches the top.
        out.score = f32::from_bits(rows[0][1]);
        rows[random][0]
    };
    out.target = if selected == u32::MAX {
        i32::from(world.unselected_building)
    } else {
        short(
            world
                .businesses
                .get(selected as usize)
                .ok_or("card chosen business outside pool")?,
            8,
        )
    };
    Ok(())
}

pub fn choose(
    kind: u32,
    p: &mut Player,
    world: &World<'_>,
    image: &PeImage<'_>,
) -> Result<Choice, String> {
    let mut out = Choice::default();
    if blocked(0, image)?.is_none()
        || (kind == 8
            && image
                .game_data()?
                .get(crate::game_data::world::GROUP_MEMBERSHIP)
                .is_err())
    {
        return Ok(out);
    }
    let Ok(parameters) = image
        .game_data()?
        .get(crate::game_data::cards::SELECTION_PARAMETERS)
    else {
        return Ok(out);
    };
    let owner = i32::from(p.bytes[0x1bc]) + 1;
    let mut best = if matches!(kind, 5 | 6) {
        f32::from_bits(0xc7c34f80)
    } else {
        0.
    };
    let mut best_rent = 0i32;
    let mut own_seen = false;
    let mut cursor = 0;
    let mut rows = vec![[u32::MAX; 2]; if kind == 8 { 50 } else { 100 }];
    for category in 0..52 {
        if if kind == 8 {
            world.monopoly(category, image)? && blocked(category, image)?.unwrap_or(true)
        } else {
            blocked(category, image)?.unwrap_or(true)
        } {
            continue;
        }
        if kind == 7 && p.bytes[0x178 + category] == 0 {
            continue;
        }
        let mut category_score = 0.;
        let mut rent = 0i32;
        if kind == 7 {
            out.count = out.count.wrapping_add(1);
        }
        for (building, business) in world.chain(category)? {
            let b = &world.businesses[business];
            let same = i32::from(b[0xa] as i8) == owner;
            if matches!(kind, 5 | 6) {
                if same {
                    own_seen = true;
                } else {
                    let mut score = ext(prior(b))?;
                    score.add(ext(category_score)?);
                    category_score = score.to_f32();
                }
                continue;
            }
            if kind == 1 {
                out.count = out.count.wrapping_add(1);
                let mut score = ext(float(b, 0x20))?;
                score.add(ext(prior(b))?.negated());
                score.add(ext(category_score)?);
                category_score = score.to_f32();
                continue;
            }
            if kind == 7 {
                if !same {
                    rent = rent.wrapping_add(world.rent_age(building, image)?);
                }
                continue;
            }
            let info = world
                .catalog
                .row(word(b, 4) as usize)
                .ok_or("card selection catalog unresolved")?;
            if matches!(kind, 0 | 4) {
                if (info[0x5c] < 18) != (world.hour <= 9) || same || b[0xa] == 0 {
                    continue;
                }
            } else if matches!(kind, 2 | 3) {
                if !same || (kind == 3 && (info[0x5c] < 18) != (world.hour <= 14)) {
                    continue;
                }
            } else if kind == 8 {
                if same {
                    continue;
                }
            } else {
                return Err("unknown event selector".into());
            }
            out.count = out.count.wrapping_add(1);
            let mut score = if matches!(kind, 0 | 4) {
                if word(b, 0) == 0 {
                    let mut v = world.stock(b)?;
                    v.add(ext(prior(b))?);
                    ext(v.to_f32())?
                } else {
                    ext(prior(b))?
                }
            } else if matches!(kind, 2 | 3) {
                let mut v = ext(float(b, 0x20))?;
                v.add(ext(prior(b))?.negated());
                v
            } else {
                let stock = if word(b, 0) == 0 {
                    world.stock(b)?.to_f32()
                } else {
                    0.
                };
                let mut expense = ext(stock)?;
                expense.add(ext(world.utility_cost(p, b)?)?);
                expense.add(Sum::from_i32(if p.bytes[0x178 + category] != 0 {
                    0
                } else {
                    i32::from(u16::from_le_bytes(b[0x18..0x1a].try_into().unwrap()))
                }));
                let mut revenue = Sum::default();
                for i in 0..usize::from(info[0x4c]).min(6) {
                    if world.products[word(b, 4) as usize][i][0] == u32::MAX {
                        break;
                    }
                    revenue.add(ext(float(b, 0xa8 + i * 0x34))?);
                }
                revenue.add(expense.negated());
                revenue
            };
            if kind == 8 && score.compare(ext(parameters.monopoly_floor)?).is_lt() {
                score = Sum::default();
            }
            let threshold = if matches!(kind, 0 | 4) {
                parameters.external_threshold
            } else {
                parameters.owned_threshold
            };
            if !greater(score, best)?
                || (kind != 8 && p.bytes[0x13dd] == 0 && !greater(score, threshold)?)
            {
                continue;
            }
            best = score.to_f32();
            rows[cursor] = [business as u32, best.to_bits()];
            cursor += 1;
            if cursor == rows.len() {
                cursor = 0;
            }
        }
        if matches!(kind, 5 | 6) {
            if p.bytes[0x178 + category] != 0 && category_score > 0. {
                let mut reduction = ext(category_score)?;
                reduction.mul_f32(parameters.ownership_discount)?;
                let mut score = ext(category_score)?;
                score.add(reduction.negated());
                category_score = score.to_f32();
            }
            if !own_seen && category_score > best {
                best = category_score;
                out.target = category as i32;
            }
        }
        if kind == 1 && category_score > best {
            best = category_score;
            out.target = category as i32;
        }
        if kind == 7 && rent > best_rent {
            best_rent = rent;
            out.target = category as i32;
            out.score = Sum::from_i32(rent).to_f32();
        }
    }
    if matches!(kind, 5 | 6) {
        out.score = best;
    } else if !matches!(kind, 1 | 7) {
        sort(&mut rows);
        if kind == 8 {
            for i in 0..rows.len() {
                let first = f32::from_bits(rows[0][1]);
                let limit = if first.is_nan() {
                    0
                } else {
                    let mut v = ext(first)?;
                    v.mul_f32(parameters.monopoly_retention)?;
                    v.ftol_low_word()
                };
                if (limit as f64) > f64::from(f32::from_bits(rows[i][1])) {
                    rows[i][1] = 0;
                }
            }
            sort(&mut rows);
        }
        finish(&rows, cursor, p, world, &mut out)?;
    }
    Ok(out)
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
    }
    fn unblocked_category() -> usize {
        crate::gameplay_values::cards::CATEGORY_SELECTION
            .blocked
            .iter()
            .position(|&blocked| !blocked)
            .expect("gameplay_values::cards::CATEGORY_SELECTION has an unblocked category")
    }
    /// A one-section PE image holding only the category colour table: the
    /// chosen unblocked category is an ordinary street, every other category
    /// is unused (colour 0).
    fn street_image() -> Vec<u8> {
        let mut bytes = vec![0; 0x150000];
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
        let cat = unblocked_category();
        bytes[0x5385a4 + cat * 88 - 0x400000 + 0x1000] = 1;
        let table = 0x5385a0 - 0x400000 + 0x1000;
        crate::executable::world::testing::write_catalogs(&mut bytes, table, table + 52 * 88);
        for i in 0..52 {
            bytes[table + i * 88 + 4] = u8::from(i == cat);
        }
        bytes
    }

    struct Street {
        buildings: Vec<[u8; 0x394]>,
        businesses: Vec<[u8; 544]>,
        categories: Vec<[u8; 0x17c]>,
        catalog: BusinessCatalog,
        products: [[[u32; 2]; 6]; 45],
        commodities: [[u8; 0x1c]; 32],
    }

    impl Street {
        /// Business 0 is a city business on building 0. Businesses 1.. belong
        /// to player slot 1 (owner byte 2), each on the building of the same
        /// index, with the given prior-period values. All are stocked day
        /// businesses (catalog +0x5c < 18) on one chain in an unblocked
        /// category from `gameplay_values::cards::CATEGORY_SELECTION`.
        fn new(priors: &[f32]) -> Self {
            let count = priors.len() + 1;
            let mut buildings = vec![[0; 0x394]; count];
            let mut businesses = vec![[0; 544]; count];
            for i in 0..count {
                put(&mut buildings[i], 0x1c, i as u32);
                let next = if i + 1 < count {
                    0x591318 + (i as u32 + 1) * 0x394
                } else {
                    0
                };
                put(&mut buildings[i], 0x44, next);
                let b = &mut businesses[i];
                put(b, 0, 1);
                b[8..10].copy_from_slice(&(i as i16).to_le_bytes());
                b[0xa] = if i == 0 { 0 } else { 2 };
                // +0x209 period 0: the prior period is slot 3.
                let prior = if i == 0 { 900. } else { priors[i - 1] };
                put(b, 0x64, prior.to_bits());
            }
            let mut categories = vec![[0; 0x17c]; 52];
            put(&mut categories[unblocked_category()], 0x15c, 0x591318);
            Self {
                buildings,
                businesses,
                categories,
                catalog: BusinessCatalog::from_rows([[0; 116]; 45]),
                products: [[[0; 2]; 6]; 45],
                commodities: [[0; 0x1c]; 32],
            }
        }

        fn world(&self, unselected_building: i16) -> World<'_> {
            World {
                buildings: &self.buildings,
                businesses: &self.businesses,
                categories: &self.categories,
                catalog: &self.catalog,
                products: &self.products,
                commodities: &self.commodities,
                utilities: [0; 4],
                hour: 6,
                tick: 0,
                unselected_building,
            }
        }
    }

    /// Player slot 0 past its holding waiver, with an LCG whose next state is
    /// `draw` (multiplier 1, increment 0).
    fn holder(draw: u32) -> Player {
        let mut bytes = vec![0; 0x1400];
        bytes[0x13dd] = 1;
        put(&mut bytes, 0x224, draw);
        put(&mut bytes, 0x228, 1);
        Player {
            reference: 0x10010000,
            bytes,
            auxiliaries: vec![],
        }
    }

    fn shipped_unselected_building() -> i16 {
        let timetables = crate::resident::Timetables::from_timetable(
            "Timetable 7 hour16 Main_Shopping\nTimetable 63 hour16 Entertainment",
        )
        .unwrap();
        unselected_building(&timetables)
    }

    #[test]
    fn unselected_building_reads_timetable_row_94_hour_16() {
        assert_eq!(shipped_unselected_building(), -1);
        let bound =
            crate::resident::Timetables::from_timetable("Timetable 94 hour16 Main_Shopping")
                .unwrap();
        assert_eq!(unselected_building(&bound), 12);
        let other_hour =
            crate::resident::Timetables::from_timetable("Timetable 94 hour15 Main_Shopping")
                .unwrap();
        assert_eq!(unselected_building(&other_hour), -1);
    }

    #[test]
    fn monopoly_group_follows_named_district_membership() {
        // The image holds category 3's colour, but no district table at all.
        let bytes = street_image();
        let mut districts = [0; 52];
        districts[3] = 4;
        let mut membership = [[-1; 4]; 12];
        membership[4] = [3, -1, 11, -1];
        let data = crate::game_data::testing::authored_membership(districts, membership).unwrap();
        let image = PeImage::with_test_game_data(&bytes, data).unwrap();
        let mut street = Street::new(&[]);
        street.categories[3][5] = 2;
        street.categories[11][5] = 2;
        let world = street.world(-1);
        assert_eq!(world.group(3, &image).unwrap(), [3, 11]);
        assert!(world.monopoly(3, &image).unwrap());
    }

    #[test]
    fn external_business_selector_draws_among_the_top_three_rows() {
        let bytes = street_image();
        let image = PeImage::parse(&bytes).unwrap();
        // Three record-breakers fill rows 0..2. The sort's first pivot is the
        // padding moved up from row 50, which compares equal to everything,
        // so it leaves [padding, business 2, business 3, ...] in place.
        let street = Street::new(&[100., 200., 300.]);
        let world = street.world(shipped_unselected_building());
        for (draw, target) in [(1 << 16, 2), (2 << 16, 3), (0, -1), (3 << 16, -1)] {
            let mut p = holder(draw);
            let choice = choose(0, &mut p, &world, &image).unwrap();
            assert_eq!((choice.target, choice.count), (target, 3), "draw {draw:#x}");
            assert_eq!(word(&p.bytes, 0x224), draw);
            assert!(choice.score.is_nan());
        }
    }

    #[test]
    fn missing_selection_parameters_leave_player_rng_and_target_untouched() {
        use crate::game_data::{
            Absence, Requirement, SourceId, StoreBuilder,
            cards::{CATEGORY_SELECTION, SELECTION_PARAMETERS},
        };
        let bytes = street_image();
        let mut builder = StoreBuilder::new(crate::executable::notice::Report::default());
        builder
            .declare(
                CATEGORY_SELECTION,
                SourceId(0),
                0,
                vec![Requirement::Optional("Event card targeting")],
                vec![],
            )
            .unwrap();
        builder
            .insert(
                CATEGORY_SELECTION,
                crate::gameplay_values::cards::CATEGORY_SELECTION,
                false,
            )
            .unwrap();
        builder
            .declare(
                SELECTION_PARAMETERS,
                SourceId(0),
                0,
                vec![Requirement::Optional("Event card targeting")],
                vec![],
            )
            .unwrap();
        builder
            .unavailable(SELECTION_PARAMETERS, Absence::Missing)
            .unwrap();
        let image = PeImage::with_test_game_data(&bytes, builder.finish().unwrap()).unwrap();
        let street = Street::new(&[100., 200., 300.]);
        let world = street.world(-1);
        let mut player = holder(0x1234_5678);
        let before = player.bytes.clone();
        for _ in 0..3 {
            let choice = choose(0, &mut player, &world, &image).unwrap();
            assert_eq!((choice.target, choice.count), (-1, 0));
        }
        assert_eq!(player.bytes, before);
        assert_eq!(
            image
                .game_data()
                .unwrap()
                .capabilities()
                .notices()
                .iter()
                .filter(|notice| notice.feature == "Event card targeting")
                .count(),
            1
        );
    }

    #[test]
    fn external_business_selector_skips_city_and_own_businesses() {
        let bytes = street_image();
        let image = PeImage::parse(&bytes).unwrap();
        // City business 0 (900) and the holder's own business 3 (999) would
        // both beat every rival, but neither is a candidate.
        let mut street = Street::new(&[100., 200., 999., 300.]);
        street.businesses[3][0xa] = 1;
        let world = street.world(shipped_unselected_building());
        let choice = choose(0, &mut holder(2 << 16), &world, &image).unwrap();
        assert_eq!((choice.target, choice.count), (4, 3));
    }

    #[test]
    fn external_business_selector_never_picks_a_lone_candidate() {
        let bytes = street_image();
        let image = PeImage::parse(&bytes).unwrap();
        // The sort swaps the only retained row (row 0) with padding row 50
        // and stops there, so the pick reads padding.
        let street = Street::new(&[100.]);
        let world = street.world(shipped_unselected_building());
        let mut p = holder(0x1234_5678);
        let choice = choose(0, &mut p, &world, &image).unwrap();
        assert_eq!((choice.target, choice.count), (-1, 1));
        assert_eq!(word(&p.bytes, 0x224), 0x1234_5678, "one row draws nothing");
    }

    #[test]
    fn external_business_selector_without_a_candidate_never_targets_building_0() {
        let bytes = street_image();
        let image = PeImage::parse(&bytes).unwrap();
        // Counted but never retained: no score beats the starting best of 0.
        let street = Street::new(&[-50., 0.]);
        let world = street.world(shipped_unselected_building());
        let mut p = holder(0x1234_5678);
        let choice = choose(0, &mut p, &world, &image).unwrap();
        assert_eq!((choice.target, choice.count), (-1, 2));
        assert_eq!(word(&p.bytes, 0x224), 0x1234_5678, "no draw without a row");
        // After 15:00 only non-day businesses qualify, so none is counted.
        let mut late = street.world(shipped_unselected_building());
        late.hour = 15;
        let choice = choose(0, &mut holder(0), &late, &image).unwrap();
        assert_eq!((choice.target, choice.count), (-1, 0));
    }

    #[test]
    #[ignore = "requires complete original event-selector observations"]
    fn matches_native_selection() {
        replay_native("EXE");
    }
    /// Older copies hold the same card values at other positions, so the 1.4
    /// observations hold for them too.
    #[test]
    #[ignore = "requires complete original event-selector observations and the 1.0, 1.2 and 1.3 executables"]
    fn older_versions_matches_native_selection() {
        for executable in ["EXE_10", "EXE_12", "EXE_13"] {
            replay_native(executable);
        }
    }
    fn replay_native(executable: &str) {
        let data = std::fs::read(crate::fixtures::path("NATIVE_EVENT_SELECTION")).unwrap();
        let exe = std::fs::read(crate::fixtures::path(executable)).unwrap();
        let image = PeImage::parse(&exe).unwrap();
        let mut r = Reader(&data);
        assert_eq!(r.take(8), b"MTECSE01");
        assert_eq!(r.word(), 2);
        assert_eq!(r.word(), 0x037f);
        for case in 0..r.word() {
            let [kind, hour, tick, unselected, enabled, target, score, count] =
                std::array::from_fn::<_, 8, _>(|_| r.word());
            let mut p = Player {
                reference: 0x10010000,
                bytes: r.blob().to_vec(),
                auxiliaries: vec![],
            };
            let buildings: Vec<[u8; 0x394]> = r
                .blob()
                .chunks_exact(0x394)
                .map(|b| b.try_into().unwrap())
                .collect();
            let businesses: Vec<[u8; 544]> = r
                .blob()
                .chunks_exact(544)
                .map(|b| b.try_into().unwrap())
                .collect();
            let categories: Vec<[u8; 0x17c]> = r
                .blob()
                .chunks_exact(0x17c)
                .map(|b| b.try_into().unwrap())
                .collect();
            let catalog = BusinessCatalog::from_rows(
                r.blob()
                    .chunks_exact(116)
                    .map(|b| b.try_into().unwrap())
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap(),
            );
            let raw = r.blob();
            let products = std::array::from_fn(|i| {
                std::array::from_fn(|j| [word(raw, i * 48 + j * 8), word(raw, i * 48 + j * 8 + 4)])
            });
            let commodities: [[u8; 28]; 32] = r
                .blob()
                .chunks_exact(28)
                .map(|b| b.try_into().unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            let expected = r.blob();
            let world = World {
                buildings: &buildings,
                businesses: &businesses,
                categories: &categories,
                catalog: &catalog,
                products: &products,
                commodities: &commodities,
                utilities: [enabled as u8; 4],
                hour: hour as i32,
                tick,
                unselected_building: unselected as i16,
            };
            let result = choose(kind, &mut p, &world, &image)
                .unwrap_or_else(|e| panic!("case{case} kind{kind}: {e}"));
            assert_eq!(
                [result.target as u32, result.score.to_bits(), result.count],
                [target, score, count],
                "case{case} kind{kind}"
            );
            assert_eq!(p.bytes, expected, "player case{case}");
        }
        assert!(r.0.is_empty());
    }
}
