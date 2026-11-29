//! Original 4d87e0..4d8f53 instance methods over the live business pool.
use crate::{
    lua4::{Runtime, Value},
    player_manager::word,
    x87::{Precision, Sum},
};

const FIRST: u32 = 800;
const METHODS: [(&str, u32, usize); 12] = [
    ("SetOwner", 734, 1),
    ("GetOwner", FIRST, 0),
    ("GetTotalSales", FIRST + 1, 0),
    ("GetProfit", FIRST + 2, 0),
    ("GetType", FIRST + 3, 0),
    ("GetPropertyAddress", FIRST + 4, 0),
    ("GetCommodityPriceByType", FIRST + 5, 1),
    ("SetCommodityPriceByType", FIRST + 6, 2),
    ("GetCommodityPriceByIndex", FIRST + 7, 1),
    ("SetCommodityPriceByIndex", FIRST + 8, 2),
    ("GetCommodityStockByType", FIRST + 9, 1),
    ("GetCommodityStockByIndex", FIRST + 10, 1),
];

pub(super) fn register(vm: &mut Runtime) -> Result<(), String> {
    vm.execute("Business table", b"Business={}", &mut |_, _| {
        Err("unexpected Business registration callback".into())
    })?;
    for index in 0..600 {
        vm.execute("Business entry", b"openmt_business={}", &mut |_, _| {
            Err("unexpected Business registration callback".into())
        })?;
        for (name, id, arguments) in METHODS {
            vm.register_business_method("openmt_business", name, id, index, arguments)?;
        }
        vm.execute(
            "Business index",
            format!("Business[{index}]=openmt_business; openmt_business=nil").as_bytes(),
            &mut |_, _| Err("unexpected Business registration callback".into()),
        )?;
    }
    Ok(())
}

pub(super) fn contains(id: u32) -> bool {
    (FIRST..=FIRST + 10).contains(&id)
}

pub(super) struct World<'a> {
    pub businesses: &'a mut [[u8; 544]],
    pub buildings: &'a [[u8; 916]],
    pub categories: &'a [[u8; 380]; 52],
    pub catalog: &'a crate::business_script::State,
    pub commodities: &'a crate::commodity_script::State,
    pub category_base: u32,
    pub precision: Precision,
}

// Native price indexing is unchecked, and stock indexing checks only slot<count.
// Preserve accesses within the record (including slot -1); reject addresses that
// leave it rather than reproducing native invalid-memory faults.
fn offset(base: i64, stride: i64, slot: i32, size: usize) -> Result<usize, String> {
    usize::try_from(base + stride * i64::from(slot))
        .ok()
        .filter(|at| *at <= 544 - size)
        .ok_or_else(|| "Business commodity access leaves record".into())
}

fn set_price(business: &mut [u8; 544], slot: i32, value: f64) -> Result<Option<f64>, String> {
    let at = offset(0x1ec, 4, slot, 4)?;
    // FCOM C0 clamps both below-minimum and unordered inputs. Only the
    // pending price and dirty byte change; command18 applies it later.
    let value = value.max(f64::from(0.1f32)) as f32;
    business[at..at + 4].copy_from_slice(&value.to_le_bytes());
    business[0x208] = 1;
    Ok(None)
}

pub(super) fn handle(
    id: u32,
    args: &[Value],
    world: &mut World<'_>,
) -> Result<Option<f64>, String> {
    let number = |at| match args.get(at) {
        Some(Value::Number(value)) => Ok(*value),
        _ => Err("Business method requires numeric bridge arguments"),
    };
    let index = crate::economy::ftol_low_word(number(0)?) as usize;
    let business = world
        .businesses
        .get_mut(index)
        .ok_or("Business receiver leaves pool")?;
    match id - FIRST {
        0 => return Ok(Some(f64::from(business[10] as i8))),
        2 => {
            // 462350: thirteen sequential FADDs, then the callback's f64 store.
            let mut total = Sum::default();
            for at in (0x24..0x58).step_by(4) {
                total = world
                    .precision
                    .add(total, Sum::from_f32(f32::from_bits(word(business, at)))?);
            }
            return Ok(Some(total.to_f64()));
        }
        3 => return Ok(Some(f64::from(word(business, 4) as i32))),
        4 => {
            let building = i16::from_le_bytes(business[8..10].try_into().unwrap());
            if building == -1 {
                return Ok(Some(-1.));
            }
            let building = world
                .buildings
                .get(building as usize)
                .ok_or("Business building leaves pool")?;
            let offset = word(building, 0x40)
                .checked_sub(world.category_base)
                .ok_or("Business property precedes pool")?;
            let category = world
                .categories
                .get((offset / 380) as usize)
                .filter(|_| offset % 380 == 0)
                .ok_or("Business property leaves pool")?;
            return Ok(Some(f64::from(i16::from_le_bytes(
                category[..2].try_into().unwrap(),
            ))));
        }
        7 => {
            let slot = crate::economy::ftol_low_word(number(1)?);
            let at = offset(0x1c4, 4, slot, 4)?;
            return Ok(Some(f64::from(f32::from_bits(word(business, at)))));
        }
        8 => {
            return set_price(
                business,
                crate::economy::ftol_low_word(number(1)?),
                number(2)?,
            );
        }
        _ => {}
    }
    let kind = word(business, 4) as usize;
    let info = world
        .catalog
        .info
        .row(kind)
        .ok_or("Business type leaves catalog")?;
    let products = world
        .catalog
        .products
        .get(kind)
        .ok_or("Business products leave catalog")?;
    let count = usize::from(info[0x4c]);
    if count > 6 {
        return Err("Business commodity count exceeds six slots".into());
    }
    if id == FIRST + 1 {
        let history = usize::from(business[0x209]);
        if history >= 4 {
            return Err("Business sales history leaves four periods".into());
        }
        let mut total = 0i32;
        for (slot, product) in products[..count].iter().enumerate() {
            if product[0] == u32::MAX {
                break;
            }
            let at = 0x82 + slot * 0x34 + history * 2;
            total += i32::from(u16::from_le_bytes(business[at..at + 2].try_into().unwrap()));
        }
        return Ok(Some(f64::from(total)));
    }
    let selector = crate::economy::ftol_low_word(number(1)?);
    let by_type = matches!(id - FIRST, 5 | 6 | 9);
    let keys = if by_type {
        products[..count]
            .iter()
            .map(|entry| {
                world
                    .commodities
                    .rows
                    .get(entry[0] as usize)
                    .map(|row| word(row, 0))
                    .ok_or_else(|| "Business commodity key leaves table".to_string())
            })
            .collect::<Result<Vec<_>, _>>()?
    } else {
        Vec::new()
    };
    let slot = if by_type {
        keys.iter()
            .position(|&key| key == selector as u32)
            .map_or(-1, |slot| slot as i32)
    } else {
        selector
    };
    match id - FIRST {
        5 => Ok(Some(f64::from(crate::resident::purchase_price(
            business,
            &keys,
            selector as u32,
        )?))),
        6 => set_price(business, slot, number(2)?),
        9 | 10 => {
            if slot >= count as i32 {
                return Err("Business stock slot leaves catalog".into());
            }
            let stock = if slot >= 0 {
                crate::save::SavedBusiness { bytes: business }
                    .stock_target(slot as usize)
                    .ok_or("Business stock slot leaves record")?
                    .0
            } else {
                let at = offset(0x80, 0x34, slot, 2)?;
                u16::from_le_bytes(business[at..at + 2].try_into().unwrap())
            };
            Ok(Some(f64::from(stock)))
        }
        _ => Err("unknown Business method".into()),
    }
}

#[cfg(test)]
mod tests;
