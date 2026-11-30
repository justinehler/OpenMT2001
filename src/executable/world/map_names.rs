//! Bounded native name-lookup products; strings remain in the user's file.
use super::category_catalog;
use crate::executable::instruction_shape::matches as shape;
use crate::executable::{raw_pe::RawPe, schema::UserVa};

pub const MAP_NAMES: &str = "world.map_name_bindings";
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapNames {
    pub categories: [String; 52],
    pub building_kinds: [String; 3],
    pub resident_classes: [String; 3],
}
impl MapNames {
    pub fn extract(raw: &RawPe<'_>) -> Result<Self, String> {
        super::discovery_bound(raw, MAP_NAMES)?;
        Ok(Self {
            categories: category_catalog(raw)?.rows.map(|row| row.name),
            building_kinds: names(raw, 46)?,
            resident_classes: names(raw, 84)?,
        })
    }
}
fn names(raw: &RawPe<'_>, stride: u8) -> Result<[String; 3], String> {
    let mut found = None;
    // 460e50 / 45c100: a three-row, last-match-wins stricmp loop.
    // Validate the call, induction variable, end pointer and return register.
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & 0x20000000 != 0)
    {
        let bytes = raw.file_at(section.raw)?;
        for c in bytes.windows(40) {
            if !shape(c, 0, 0xb8, 0xf8, None, 5)
                || !shape(c, 5, 0x50, 0xf8, None, 1)
                || !shape(c, 6, 0x50, 0xf8, None, 1)
                || !shape(c, 7, 0xe8, 0xff, None, 5)
                || !shape(c, 12, 0x83, 0xff, Some((0xf8, 0xc0)), 3)
                || !shape(c, 15, 0x85, 0xff, Some((0xc0, 0xc0)), 2)
                || !shape(c, 17, 0x75, 0xff, None, 2)
                || !shape(c, 19, 0x8b, 0xff, Some((0xc0, 0xc0)), 2)
                || !shape(c, 21, 0x83, 0xff, Some((0xf8, 0xc0)), 3)
                || c[23] != stride // source record width is layout metadata
                || !shape(c, 24, 0x40, 0xf8, None, 1)
                || !shape(c, 25, 0x81, 0xff, Some((0xf8, 0xf8)), 6)
                || !shape(c, 31, 0x7c, 0xff, None, 2)
                || !shape(c, 33, 0x58, 0xf8, None, 1)
                || !shape(c, 34, 0x58, 0xf8, None, 1)
                || !shape(c, 35, 0x8b, 0xff, Some((0xc0, 0xc0)), 2)
                || !shape(c, 37, 0x58, 0xf8, None, 1)
                || !shape(c, 38, 0x58, 0xf8, None, 1)
                || !shape(c, 39, 0xc3, 0xff, None, 1)
                || c[0] & 7 != c[22] & 7 || c[0] & 7 != c[26] & 7
            {
                continue;
            }
            let start = super::word(&c[1..]);
            if start.checked_add(u32::from(stride) * 3) != Some(super::word(&c[27..])) {
                continue;
            }
            let Ok(rows) = raw.at(UserVa(start), usize::from(stride) * 3) else {
                continue;
            };
            let Some(names) = rows
                .chunks_exact(usize::from(stride))
                .map(|row| super::identifier(&row[..32]).map(str::to_owned))
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let Ok(names): Result<[String; 3], _> = names.try_into() else {
                continue;
            };
            if found.is_some() {
                return Err(format!("city dependency {MAP_NAMES}: ambiguous lookup"));
            }
            found = Some(names);
        }
    }
    found.ok_or_else(|| format!("city dependency {MAP_NAMES}: missing or malformed lookup"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn put(b: &mut [u8], at: usize, v: u32) {
        b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    fn fixture() -> Vec<u8> {
        let mut b = super::super::tests::fixture();
        put(&mut b, 0x19c, 0x20000000);
        for (code, table, stride) in [(0x2803, 0x2401, 46), (0x2907, 0x2505, 84)] {
            let c = &mut b[code..code + 40];
            c[0] = 0xba;
            put(c, 1, 0x709000 + table as u32 - 0x200);
            for (at, instruction) in [
                (5, &[0x52][..]),
                (6, &[0x57][..]),
                (7, &[0xe8][..]),
                (12, &[0x83, 0xc4, 12][..]),
                (15, &[0x85, 0xd2][..]),
                (17, &[0x75, 5][..]),
                (19, &[0x8b, 0xf1][..]),
                (21, &[0x83, 0xc2, stride][..]),
                (24, &[0x41][..]),
                (25, &[0x81, 0xfa][..]),
                (31, &[0x7c, (-25i8) as u8][..]),
                (33, &[0x5b][..]),
                (34, &[0x5a][..]),
                (35, &[0x8b, 0xc1][..]),
                (37, &[0x5f][..]),
                (38, &[0x5b][..]),
                (39, &[0xc3][..]),
            ] {
                c[at..at + instruction.len()].copy_from_slice(instruction);
            }
            put(
                c,
                27,
                0x709000 + table as u32 - 0x200 + u32::from(stride) * 3,
            );
            for i in 0..3 {
                let name = format!("Invented_{stride}_{i}");
                let row = table + i * usize::from(stride);
                b[row..row + name.len()].copy_from_slice(name.as_bytes());
            }
        }
        b
    }
    #[test]
    fn moved_lookup_tables_preserve_order_and_reject_ambiguous_or_short_loops() {
        let mut b = fixture();
        let n = MapNames::extract(&RawPe::parse(&b).unwrap()).unwrap();
        assert_eq!(n.building_kinds[2], "Invented_46_2");
        assert_eq!(n.resident_classes[1], "Invented_84_1");
        let mut changed = b.clone();
        changed.copy_within(0x2401..0x2401 + 3 * 46, 0x2700);
        put(&mut changed, 0x2803 + 1, 0x709000 + 0x2700 - 0x200);
        put(
            &mut changed,
            0x2803 + 27,
            0x709000 + 0x2700 - 0x200 + 3 * 46,
        );
        put(&mut changed, 0x2803 + 8, 0x17315927);
        changed[0x2803 + 14] = 20;
        changed[0x2803 + 18] = 9;
        changed[0x2803 + 32] = 11;
        assert_eq!(
            MapNames::extract(&RawPe::parse(&changed).unwrap()).unwrap(),
            n
        );
        #[cfg(feature = "lua4")]
        {
            // The native category lookup deliberately keeps the final duplicate.
            let duplicate = 0x307 + 24 * 88 + 5;
            b[duplicate..duplicate + 35].fill(0);
            b[duplicate..duplicate + 17].copy_from_slice(b"Invented block 23");
            let image = crate::pe::PeImage::parse(&b).unwrap();
            let mut args = vec![crate::lua4::Value::Number(2.); 9];
            args[0] = crate::lua4::Value::Bytes(b"Invented block 23".to_vec());
            args[6] = crate::lua4::Value::Bytes(b"invented_46_2".to_vec());
            args[8] = crate::lua4::Value::Bytes(b"Invented_84_1\0ignored".to_vec());
            let result = crate::map_script::Building::from_arguments(&args, &image)
                .unwrap()
                .unwrap();
            assert_eq!((result.category, result.kind, result.quality), (24, 2, 1));
        }
        b.copy_within(0x2803..0x2803 + 40, 0x2a01);
        assert!(
            MapNames::extract(&RawPe::parse(&b).unwrap())
                .unwrap_err()
                .contains("ambiguous")
        );
        b[0x2a01] = 0;
        b[0x2803 + 27] = 0;
        assert!(MapNames::extract(&RawPe::parse(&b).unwrap()).is_err());
    }
    #[test]
    #[ignore = "requires supplied executable; verifies each map name against its own source offset"]
    fn original_map_names_match_own_offset_oracle() {
        use sha2::{Digest, Sha256};
        let b = std::fs::read(crate::fixtures::path("EXE")).unwrap();
        let hash = format!("{:x}", Sha256::digest(&b));
        let i = super::super::KNOWN
            .iter()
            .position(|(known, _)| *known == hash)
            .unwrap();
        let offsets = [
            [0x126578, 0x12a748],
            [0x127598, 0x12b5e0],
            [0x1345c8, 0x138610],
            [0x1365d0, 0x13a6b8],
        ][i];
        let names = MapNames::extract(&RawPe::parse(&b).unwrap()).unwrap();
        for (rows, at, stride) in [
            (&names.building_kinds, offsets[0], 46),
            (&names.resident_classes, offsets[1], 84),
        ] {
            for (i, name) in rows.iter().enumerate() {
                assert_eq!(
                    name.as_bytes(),
                    b[at + i * stride..at + i * stride + 32]
                        .split(|b| *b == 0)
                        .next()
                        .unwrap()
                );
            }
        }
    }
}
