//! Original0047f930/0047f970 lazy city price and residential-rent cache.

use crate::x87::exceptional::{add, div, mul};

/// Read-only view over either saved 64-byte building prefixes or full live
/// 0x394-byte building records, avoiding per-tick prefix copies.
pub trait BuildingRows {
    fn row_count(&self) -> usize;
    fn prefix(&self, index: usize) -> &[u8];
}

impl BuildingRows for [[u8; 64]] {
    #[inline]
    fn row_count(&self) -> usize {
        self.len()
    }
    #[inline]
    fn prefix(&self, index: usize) -> &[u8] {
        &self[index]
    }
}

impl BuildingRows for [[u8; crate::building_pool::RECORD_SIZE]] {
    #[inline]
    fn row_count(&self) -> usize {
        self.len()
    }
    #[inline]
    fn prefix(&self, index: usize) -> &[u8] {
        &self[index][..64]
    }
}

impl BuildingRows for Vec<[u8; 64]> {
    #[inline]
    fn row_count(&self) -> usize {
        self.len()
    }
    #[inline]
    fn prefix(&self, index: usize) -> &[u8] {
        &self[index]
    }
}

impl BuildingRows for Vec<[u8; crate::building_pool::RECORD_SIZE]> {
    #[inline]
    fn row_count(&self) -> usize {
        self.len()
    }
    #[inline]
    fn prefix(&self, index: usize) -> &[u8] {
        &self[index][..64]
    }
}

pub struct Inputs<'a> {
    pub businesses: &'a [[u8; 544]],
    pub buildings: &'a [[u8; 64]],
    pub catalogs: &'a crate::shopping::Catalogs,
    pub commodities: &'a [crate::resident::Commodity; 32],
}

/// Only the price/rent cache portion of the larger original statistics object.
/// World reset/load callers invalidate it; occupancy alone does not refresh it.
pub struct Cache {
    pub dirty: bool,
    pub prices: [f32; 32],
    pub rent: f32,
}

impl Cache {
    /// Mark the lazy refresh pending without pretending to execute the rest of
    /// the original statistics reset0047f8e0 and its unrelated callees.
    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    pub fn price(&mut self, commodity: usize, inputs: &Inputs<'_>) -> Result<f32, String> {
        self.ensure_current(inputs)?;
        self.prices
            .get(commodity)
            .copied()
            .ok_or("market commodity outside table".into())
    }

    pub fn residential_rent(&mut self, inputs: &Inputs<'_>) -> Result<f32, String> {
        self.ensure_current(inputs)?;
        Ok(self.rent)
    }

    pub fn residential_rent_rows<B: BuildingRows + ?Sized>(
        &mut self,
        businesses: &[[u8; 544]],
        buildings: &B,
        catalogs: &crate::shopping::Catalogs,
        commodities: &[crate::resident::Commodity; 32],
    ) -> Result<f32, String> {
        self.ensure_current_rows(businesses, buildings, catalogs, commodities)?;
        Ok(self.rent)
    }

    fn ensure_current(&mut self, inputs: &Inputs<'_>) -> Result<(), String> {
        self.ensure_current_rows(
            inputs.businesses,
            inputs.buildings,
            inputs.catalogs,
            inputs.commodities,
        )
    }

    fn ensure_current_rows<B: BuildingRows + ?Sized>(
        &mut self,
        businesses: &[[u8; 544]],
        buildings: &B,
        catalogs: &crate::shopping::Catalogs,
        commodities: &[crate::resident::Commodity; 32],
    ) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        // Both native getters clear this before calling0047faa0. Failed
        // validation preserves mutations already made and does not retry.
        self.dirty = false;
        if businesses.len() != 600 || !(600..=601).contains(&buildings.row_count()) {
            return Err("market refresh requires complete business/building pools".into());
        }
        self.prices.fill(0.);
        for (commodity, cached) in self.prices.iter_mut().enumerate() {
            let mut count = 0_i32;
            for business in businesses {
                if business[8..10] == [255, 255] {
                    continue;
                }
                // Eligibility462ec0 uses catalog membership, not the business
                // active flag, discriminator, stock or opening hours.
                let kind = u32::from_le_bytes(business[4..8].try_into().unwrap()) as usize;
                let catalog = catalogs
                    .commodities
                    .get(kind)
                    .ok_or("market business kind outside catalog table")?;
                let Some(slot) = catalog.iter().position(|&id| id == commodity as u32) else {
                    continue;
                };
                if slot >= 6 {
                    return Err("market catalog exceeds native price slots".into());
                }
                let at = 0x1c4 + slot * 4;
                let price = f32::from_le_bytes(business[at..at + 4].try_into().unwrap());
                *cached = add(f64::from(*cached), f64::from(price)) as f32;
                count += 1;
            }
            let baseline = commodities[commodity];
            if [baseline.markup, baseline.value, *cached]
                .iter()
                .all(|v| v.is_finite())
            {
                let mut price = crate::x87::Sum::from_f32(baseline.markup)?;
                price.mul_f32(baseline.value)?;
                price.add_f32(*cached)?;
                price.div(crate::x87::Sum::from_i32(count + 1))?;
                *cached = price.to_f32();
            } else {
                *cached = div(
                    add(
                        mul(f64::from(baseline.value), f64::from(baseline.markup)),
                        f64::from(*cached),
                    ),
                    f64::from(count + 1),
                ) as f32;
            }
        }
        self.rent = 0.;
        let mut capacity = 0_i32;
        for row_index in 0..buildings.row_count().min(600) {
            let building = buildings.prefix(row_index);
            if building[0x3f] == 0 {
                continue;
            }
            let index = u32::from_le_bytes(building[0x1c..0x20].try_into().unwrap());
            if index == u32::MAX {
                continue;
            }
            let business = businesses
                .get(index as usize)
                .ok_or("market building business outside pool")?;
            if u32::from_le_bytes(business[..4].try_into().unwrap()) != 1 {
                continue;
            }
            let units = u16::from_le_bytes(business[0xe..0x10].try_into().unwrap());
            let rent = f32::from_le_bytes(business[0x1dc..0x1e0].try_into().unwrap());
            if rent.is_finite() && self.rent.is_finite() {
                let mut weighted = crate::x87::Sum::from_f32(rent)?;
                weighted.mul(crate::x87::Sum::from_i32(i32::from(units)));
                weighted.add_f32(self.rent)?;
                self.rent = weighted.to_f32();
            } else {
                self.rent =
                    add(mul(f64::from(rent), f64::from(units)), f64::from(self.rent)) as f32;
            }
            capacity = capacity.wrapping_add(i32::from(units));
        }
        // Zero capacity is unguarded in the original x87 calculation.
        if capacity == 0 || !self.rent.is_finite() {
            self.rent = div(f64::from(self.rent), f64::from(capacity)) as f32;
        } else {
            let mut rent = crate::x87::Sum::from_f32(self.rent)?;
            rent.div(crate::x87::Sum::from_i32(capacity))?;
            self.rent = rent.to_f32();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_city_stores_real_indefinite_rent() {
        let businesses = vec![[0; 544]; 600];
        let buildings = vec![[0; 64]; 600];
        let catalogs = crate::shopping::Catalogs {
            commodities: std::array::from_fn(|_| Vec::new()),
            fractions: std::array::from_fn(|_| Vec::new()),
        };
        let commodities = [crate::resident::Commodity {
            active: false,
            value: 1.,
            markup: 1.,
        }; 32];
        let mut cache = Cache {
            dirty: true,
            prices: [0.; 32],
            rent: 0.,
        };
        let rent = cache
            .residential_rent(&Inputs {
                businesses: &businesses,
                buildings: &buildings,
                catalogs: &catalogs,
                commodities: &commodities,
            })
            .unwrap();
        assert_eq!(rent.to_bits(), 0xffc0_0000);
        assert_eq!(cache.rent.to_bits(), rent.to_bits());
    }

    #[test]
    #[ignore = "requires original full market/rent cache observations"]
    fn matches_native_cache() {
        let bytes = std::fs::read(crate::fixtures::path("NATIVE_MARKET_CACHE")).unwrap();
        assert_eq!(&bytes[..8], b"MTCACHE1");
        let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let float = |at| f32::from_bits(word(at));
        let mut at = 12;
        for case in 0..word(8) {
            let getter = word(at);
            let commodity = word(at + 4) as usize;
            at += 8;
            let mut cache = Cache {
                dirty: word(at) != 0,
                prices: std::array::from_fn(|i| float(at + 4 + i * 4)),
                rent: float(at + 132),
            };
            at += 136;
            let businesses: Vec<[u8; 544]> = bytes[at..at + 600 * 544]
                .chunks_exact(544)
                .map(|r| r.try_into().unwrap())
                .collect();
            at += 600 * 544;
            let buildings: Vec<[u8; 64]> = bytes[at..at + 600 * 64]
                .chunks_exact(64)
                .map(|r| r.try_into().unwrap())
                .collect();
            at += 600 * 64;
            let mut catalogs = crate::shopping::Catalogs {
                commodities: std::array::from_fn(|_| Vec::new()),
                fractions: std::array::from_fn(|_| Vec::new()),
            };
            for catalog in &mut catalogs.commodities {
                let count = word(at) as usize;
                at += 4;
                *catalog = (0..count).map(|i| word(at + i * 4)).collect();
                at += count * 4;
            }
            let commodities = std::array::from_fn(|i| crate::resident::Commodity {
                active: false,
                value: float(at + i * 8),
                markup: float(at + i * 8 + 4),
            });
            at += 32 * 8;
            let inputs = Inputs {
                businesses: &businesses,
                buildings: &buildings,
                catalogs: &catalogs,
                commodities: &commodities,
            };
            let result = match getter {
                0 => cache.residential_rent(&inputs),
                1 => cache.price(commodity, &inputs),
                _ => panic!("unsupported fixture getter"),
            }
            .unwrap();
            assert_eq!(u32::from(cache.dirty), word(at), "case {case} dirty");
            for (i, price) in cache.prices.iter().enumerate() {
                assert_eq!(
                    price.to_bits(),
                    word(at + 4 + i * 4),
                    "case {case} commodity {i}"
                );
            }
            assert_eq!(cache.rent.to_bits(), word(at + 132), "case {case} rent");
            at += 136;
            assert_eq!(result.to_bits(), word(at), "case {case} getter");
            at += 4;
        }
        assert_eq!(at, bytes.len());
    }
}
