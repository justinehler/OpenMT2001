//! Individual resident fields read by the mode-5 panel (0x409f60).
/// 0x4ba7ec..0x4ba85e: scan the live resident prefix in allocation order,
/// excluding +7e bit0 and the currently selected resident itself.
pub fn next_resident(
    residents: &[crate::resident::Resident],
    selected: Option<usize>,
) -> Option<usize> {
    let count = residents.len();
    let selected = selected.filter(|&id| id < count);
    let start = selected.map_or(0, |id| (id + 1) % count);
    (0..count.saturating_sub(usize::from(selected.is_some())))
        .map(|offset| (start + offset) % count)
        .find(|&id| residents[id].as_bytes()[0x7e] & 1 == 0)
}

#[cfg(test)]
mod cycling_tests {
    use super::next_resident;
    use crate::resident::Resident;

    #[test]
    fn resident_cycle_skips_flagged_entries_wraps_and_excludes_current() {
        let rows = [1, 0, 1, 0, 0].map(|flags| {
            let mut bytes = [0; 0x14a];
            bytes[0x7e] = flags;
            Resident::from_bytes(bytes)
        });
        assert_eq!(next_resident(&rows, None), Some(1));
        assert_eq!(next_resident(&rows, Some(1)), Some(3));
        assert_eq!(next_resident(&rows, Some(3)), Some(4));
        assert_eq!(next_resident(&rows, Some(4)), Some(1));
        assert_eq!(next_resident(&rows, Some(2)), Some(3));
        assert_eq!(next_resident(&rows, Some(99)), Some(1));
        assert_eq!(next_resident(&[], None), None);
        assert_eq!(next_resident(&rows[..1], None), None);
        assert_eq!(next_resident(&rows[1..2], None), Some(0));
        assert_eq!(next_resident(&rows[1..2], Some(0)), None);
        assert_eq!(next_resident(&rows[..3], Some(1)), None);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub category: usize,
    pub building: usize,
    pub business_kind: Option<u32>,
    pub category_kind: u32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub name: [u32; 2],
    pub age: Option<u32>,
    pub class: Option<u32>,
    pub activity: u32,
    pub home: Option<Link>,
    pub workplace: Option<Link>,
    pub home_amount: Option<f32>,
    pub cash: Option<f32>,
    pub desires: Vec<u32>,
}
fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
impl Report {
    /// Inputs belong to one live World read. Preference order, rather than
    /// commodity order or the account mask, is observable in the original list.
    pub fn from_records(
        resident: &[u8; 0x14a],
        account: Option<&[u8; 0x90]>,
        preferences: &[crate::resident::Preference],
        commodities: &[[u8; 28]; 32],
        categories: &[[u8; 0x17c]; 52],
        buildings: &[[u8; 0x394]],
        businesses: &[[u8; 544]],
    ) -> Result<Self, String> {
        let link = |at: usize, workplace: bool| -> Result<Option<Link>, String> {
            let category = resident[at] as i8;
            let building = i16::from_le_bytes(resident[at + 2..at + 4].try_into().unwrap());
            if building == -1 || (workplace && category == -1) {
                return Ok(None);
            }
            let category = usize::try_from(category).map_err(|_| "citizen category is negative")?;
            let building = usize::try_from(building).map_err(|_| "citizen building is negative")?;
            let row = buildings
                .get(building)
                .ok_or("citizen building leaves pool")?;
            let business = word(row, 0x1c);
            if workplace && business == u32::MAX {
                return Ok(None);
            }
            let business_kind = if business == u32::MAX {
                None
            } else {
                Some(word(
                    businesses
                        .get(business as usize)
                        .ok_or("citizen business leaves pool")?,
                    4,
                ))
            };
            Ok(Some(Link {
                category,
                building,
                business_kind,
                category_kind: word(
                    categories
                        .get(category)
                        .ok_or("citizen category leaves pool")?,
                    0,
                ),
            }))
        };
        let home = link(0x0c, false)?;
        let workplace = link(0x54, true)?;
        // 0x460410 reads the HOME business's +1dc, not the workplace wage.
        let home_amount = if let Some(home) = &home {
            let business = word(&buildings[home.building], 0x1c);
            Some(if business == u32::MAX {
                0.
            } else {
                f32::from_bits(word(&businesses[business as usize], 0x1dc))
            })
        } else {
            None
        };
        let desires = if let Some(account) = account {
            preferences
                .iter()
                .filter_map(|p| {
                    let index = p.commodity as usize;
                    (index < 32 && f32::from_bits(word(account, 4 + index * 4)) != 0.)
                        .then(|| word(&commodities[index], 4))
                })
                .collect()
        } else {
            Vec::new()
        };
        Ok(Self {
            name: [word(resident, 4), word(resident, 8)],
            age: [0x460, 0x461, 0x462, 0x463, 0x5b6]
                .get(word(resident, 0) as usize)
                .copied(),
            class: [0x678, 0x677, 0x679]
                .get(word(resident, 0x3c) as usize)
                .copied(),
            activity: match word(resident, 0xcc) {
                0 => 0x491,
                1 => 0x48d,
                2 => 0x48e,
                3 => 0x493,
                4 => 0x48f,
                5 => 0x490,
                6 => 0x494,
                7 => 0x496,
                8 => 0x495,
                9 => 0x497,
                11 => 0x49b,
                _ => 0x49a,
            },
            home,
            workplace,
            home_amount,
            cash: account.map(|a| f32::from_bits(word(a, 0x88))),
            desires,
        })
    }
    #[cfg(feature = "lua4")]
    pub fn from_world(world: &crate::level_startup::World, id: usize) -> Result<Self, String> {
        let resident = world
            .ledgers
            .residents
            .nodes
            .get(id)
            .ok_or("citizen leaves resident pool")?;
        let account = usize::try_from(resident.account_index())
            .ok()
            .and_then(|i| world.ledgers.residents.accounts.get(i));
        let preferences = world
            .configuration
            .preferences
            .get(resident.preference_index())
            .unwrap_or(&[]);
        Self::from_records(
            resident.as_bytes(),
            account.map(|a| a.as_bytes()),
            preferences,
            &world.commodities.rows,
            &world.categories,
            &world.buildings,
            &world.ledgers.businesses,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn citizen_panel_fields_follow_live_resident_and_preference_order() {
        let mut resident = [0; 0x14a];
        for (at, value) in [(0, 4_u32), (4, 123), (8, 456), (0x3c, 1), (0xcc, 8)] {
            resident[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        resident[0x0e..0x10].copy_from_slice(&0_i16.to_le_bytes());
        resident[0x54] = 1;
        resident[0x56..0x58].copy_from_slice(&1_i16.to_le_bytes());
        let mut account = [0; 0x90];
        account[0x88..0x8c].copy_from_slice(&123.5_f32.to_le_bytes());
        account[4..8].copy_from_slice(&2_f32.to_le_bytes());
        account[12..16].copy_from_slice(&3_f32.to_le_bytes());
        let mut commodities = [[0; 28]; 32];
        for (i, row) in commodities.iter_mut().enumerate() {
            row[4..8].copy_from_slice(&(1000 + i as u32).to_le_bytes());
        }
        let preferences = [2, 1, 0].map(|commodity| crate::resident::Preference {
            commodity,
            factor: 1.,
        });
        let mut buildings = [[0; 0x394]; 2];
        buildings[1][0x1c..0x20].copy_from_slice(&1_u32.to_le_bytes());
        let mut businesses = [[0; 544]; 2];
        businesses[0][0x1dc..0x1e0].copy_from_slice(&27.5_f32.to_le_bytes());
        businesses[1][4..8].copy_from_slice(&6_u32.to_le_bytes());
        let categories = [[0; 0x17c]; 52];
        let mut report = Report::from_records(
            &resident,
            Some(&account),
            &preferences,
            &commodities,
            &categories,
            &buildings,
            &businesses,
        )
        .unwrap();
        assert_eq!(report.name, [123, 456]);
        assert_eq!(
            (report.age, report.class, report.activity),
            (Some(0x5b6), Some(0x677), 0x495)
        );
        assert_eq!(report.home_amount, Some(27.5));
        assert_eq!(report.cash, Some(123.5));
        assert_eq!(report.desires, [1002, 1000]);
        assert_eq!(report.workplace.unwrap().business_kind, Some(6));
        resident[0x0e..0x10].copy_from_slice(&(-1_i16).to_le_bytes());
        resident[0x54] = 255;
        report = Report::from_records(
            &resident,
            None,
            &preferences,
            &commodities,
            &categories,
            &buildings,
            &businesses,
        )
        .unwrap();
        assert!(report.home.is_none() && report.workplace.is_none());
        assert_eq!(report.cash, None);
        assert!(report.desires.is_empty());
    }
}
