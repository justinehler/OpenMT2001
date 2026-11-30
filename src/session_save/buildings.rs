use crate::save::SaveFile;

pub(super) fn restore(
    save: &SaveFile<'_>,
    restored: &mut [[u8; 916]],
    buildings: &[u8],
) -> Result<(), String> {
    if buildings.len() != restored.len() * 916 {
        return Err("V2 building pool size differs".into());
    }
    // Native 447d70 copies the saved prefixes, then 445f50 reassigns +18
    // as each building is attached in category-chain order. Demolition leaves
    // gaps in the saved positions, so compare the two serialized sections,
    // not the runtime prefixes after that legitimate native fixup.
    let native = save.building_prefixes()?;
    for ((dst, src), prefix) in restored
        .iter_mut()
        .zip(buildings.as_chunks::<916>().0)
        .zip(native.as_chunks::<64>().0)
    {
        if prefix != &src[..64] {
            return Err("V2/native building prefixes disagree".into());
        }
        // Keep native geometry, category links and rebuilt list positions.
        dst[0x58..0x80].copy_from_slice(&src[0x58..0x80]);
    }
    Ok(())
}

#[cfg(test)]
mod session_save_tests {
    use super::*;
    use crate::{building_pool, player_manager::put, save::restore as native_restore};

    struct Geometry;
    impl building_pool::GeometryBinding for Geometry {
        fn prepare(&mut self, _: usize, _: &mut [u8; 916]) -> Result<(), String> {
            Ok(())
        }
        fn model_height(&mut self, _: u32) -> Result<f32, String> {
            Ok(10.)
        }
    }

    #[test]
    fn session_save_accepts_rebuilt_building_positions_and_retains_chain_order() {
        let mut buildings = vec![[0; 916]; 600];
        // Removing the middle building leaves its survivor's old position 2.
        // Reusing that slot appends a new position 2 after the survivor.
        for (slot, position) in [(0, 0), (2, 2), (1, 2)] {
            put(&mut buildings[slot], 0, slot as u32);
            buildings[slot][0x18] = position;
            buildings[slot][0x3f] = 1;
            buildings[slot][0x58..0x80].fill(slot as u8 + 1);
        }
        let mut payload = vec![0; 0xb270];
        for (dst, src) in payload[..0x9600]
            .as_chunks_mut::<64>()
            .0
            .iter_mut()
            .zip(&buildings)
        {
            dst.copy_from_slice(&src[..64]);
        }
        let category = &mut payload[0x9600..0x9600 + 140];
        put(category, 8, 3);
        for (index, id) in [0, 2, 1].into_iter().enumerate() {
            put(category, 12 + index * 4, id);
        }
        let bytes = [
            4u32.to_le_bytes().as_slice(),
            (payload.len() as u32).to_le_bytes().as_slice(),
            &payload,
            &[0xff; 4],
            &[0; 4],
        ]
        .concat();
        let save = SaveFile::parse(&bytes).unwrap();
        let extension = buildings.as_flattened().to_vec();
        let mut restored = vec![[0; 916]; 600];
        let mut categories = [[0; 380]; 52];
        native_restore::buildings(
            save.building_record().unwrap(),
            &mut restored,
            &mut categories,
            [0x591318, 0x617628],
            &mut [0; 2],
            &mut Geometry,
        )
        .unwrap();
        assert_eq!(restored[2][0x18], 1);
        assert_eq!(buildings[2][0x18], 2);
        restore(&save, &mut restored, &extension).unwrap();
        assert_eq!(restored[2][0x18], 1);
        assert_eq!(restored[1][0x18], 2);
        assert_eq!(
            u32::from_le_bytes(categories[0][0x15c..0x160].try_into().unwrap()),
            0x591318
        );
        assert_eq!(
            u32::from_le_bytes(restored[0][0x44..0x48].try_into().unwrap()),
            0x591318 + 2 * 916
        );
        assert_eq!(
            u32::from_le_bytes(restored[2][0x44..0x48].try_into().unwrap()),
            0x591318 + 916
        );
        assert_eq!(restored[2][0x58..0x80], buildings[2][0x58..0x80]);
        // Agreement is still required for every saved byte, including +18.
        for offset in [0x18, 0x2d] {
            let mut changed = extension.clone();
            changed[2 * 916 + offset] ^= 1;
            assert_eq!(
                restore(&save, &mut restored, &changed),
                Err("V2/native building prefixes disagree".into())
            );
        }
    }
}
