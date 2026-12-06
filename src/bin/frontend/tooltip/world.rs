//! Original 43e0a0 captions for city properties and pickable 3D descriptors.
use crate::{
    selection::Hit,
    ui_text::case_zero_text::{Fonts, Text},
};
use openmt2001::{
    board::Block,
    game_data::interface::DescriptorCaptions,
    packed_language::PackedLanguage,
    prompt_format::{self, Argument},
    render_scene::InspectionBuilding,
};

/// Retain primary identity across interface updates for the caption dwell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    City(Hit),
    Descriptor { kind: u16, id: usize },
}
impl From<Hit> for Target {
    fn from(hit: Hit) -> Self {
        Self::City(hit)
    }
}

/// The descriptor kind whose caption the language bank also holds, and its row.
const BANKED_KIND: u16 = 9;
const BANKED_ROW: u32 = 2084;

/// These five 43e0a0 branches use literal add_format strings, not language IDs
/// or owner/type substitutions (43e155, 43e19e, 43e1b6, 43e1ce, 43e1e6), so
/// they come from the player's executable; without them the engine words the
/// caption itself, or takes the language row that carries the same one.
/// These formatter arms do not establish city pick eligibility: 4c2ba0 never
/// walks their pools. Keep the literal formatting separate from the picker.
pub fn descriptor_caption(
    kind: u16,
    captions: Option<&DescriptorCaptions>,
    language: &PackedLanguage,
) -> Result<Option<Vec<u8>>, String> {
    let text = match captions {
        Some(captions) => captions.get(kind),
        None if kind == BANKED_KIND => {
            return language.row(BANKED_ROW).map(|row| Some(row.to_vec()));
        }
        None => openmt2001::engine_wording::descriptor_caption(kind),
    };
    let Some(text) = text else {
        return Ok(None);
    };
    prompt_format::map_text(text, language.row(0)?)
        .map(Some)
        .ok_or_else(|| "hover descriptor character map incomplete".into())
}

/// 4c2ba0 clears the primary over empty space and unlinked buildings. A block
/// descriptor reads its metadata label; a related building reads its business
/// proprietor (business+0a), never the land owner (building+2d).
pub fn caption(
    hit: Option<Target>,
    blocks: &[Block],
    buildings: &[InspectionBuilding],
    players: &[[u8; 0x1b8]],
    captions: Option<&DescriptorCaptions>,
    language: &PackedLanguage,
) -> Result<Option<Vec<u8>>, String> {
    let Some(target) = hit else { return Ok(None) };
    let hit = match target {
        Target::City(hit) => hit,
        Target::Descriptor { kind, .. } => return descriptor_caption(kind, captions, language),
    };
    let block = blocks
        .get(hit.category)
        .ok_or("hover caption block missing")?;
    let Some(index) = hit.building else {
        return language.row(block.text_id).map(|row| Some(row.to_vec()));
    };
    let building = buildings
        .get(index)
        .ok_or("hover caption building missing")?;
    let business = building
        .business()
        .map(|b| (&b.record, b.name_text_id))
        .or_else(|| {
            building
                .initialized_apartment
                .as_ref()
                .map(|b| (&b.record, b.name_text_id))
        });
    let Some((record, name_id)) = business else {
        return Ok(None);
    };
    let owner = record[0xa];
    let proprietor = if owner == 0 {
        None
    } else {
        let Some(player) = players.get(usize::from(owner - 1)) else {
            return Ok(None);
        };
        // These financial/save prefixes start at runtime+4. Original43e255
        // reads runtime player+158, hence prefix+154 (not prefix+158).
        let name = &player[0x154..];
        let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
        Some(&name[..end])
    };
    business_caption(proprietor, name_id, language).map(Some)
}

/// 43e0a0's related-building text: a business without a proprietor reads
/// packed row8 with The City (1116) and the business-name ID (43e231); with
/// one, row9 maps the literal player name and copies the type row (43e255).
pub fn business_caption(
    proprietor: Option<&[u8]>,
    name_id: u32,
    language: &PackedLanguage,
) -> Result<Vec<u8>, String> {
    let mapped_name;
    let (template, arguments) = match proprietor {
        None => (8, [Argument::Word(1116), Argument::Word(name_id)]),
        Some(name) => {
            mapped_name = prompt_format::map_text_lossy(name, language.row(0)?);
            (9, [Argument::Glyphs(&mapped_name), Argument::Word(name_id)])
        }
    };
    let rows = language
        .rows()
        .into_iter()
        .map(<[u8]>::to_vec)
        .collect::<Vec<_>>();
    let output = prompt_format::resource(language.row(template)?, &rows, &arguments);
    if !output.complete {
        return Err("hover caption formatting incomplete".into());
    }
    Ok(output.glyphs)
}

/// The actual NoticeVisual emitter supplies wrapping at width150 and measures
/// font0 with line gap2, rather than rejecting long player/business names.
pub(super) fn layout(fonts: &Fonts, glyphs: &[u8]) -> Result<(Vec<Vec<u8>>, [f32; 2]), String> {
    let mut fonts = fonts.clone();
    let mut text = Text::normal_fields();
    text.bounds = [0., 0., 150., 480.];
    text.gap = 2;
    let glyphs = fonts.supported_text(glyphs)?;
    text.append_glyphs(&mut fonts, &glyphs)?;
    text.measure(&mut fonts)?;
    let rows = (0..text.group.count)
        .map(|i| text.group.row(i).map(<[u8]>::to_vec))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((rows, [text.extent[2], text.extent[3]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn language() -> PackedLanguage {
        let mut rows = vec![vec![]; 2300];
        rows[0] = (0..224).map(|n| n as u8).collect();
        let packed = |s: &[u8]| s.iter().map(|b| b - 32).collect::<Vec<_>>();
        rows[8] = packed(b"%i / %i");
        rows[9] = packed(b"%s - %i");
        rows[100] = packed(b"Kite stall");
        rows[101] = packed(b"Rope yard");
        rows[1116] = packed(b"The Guild");
        rows[2245] = packed(b"HERON WALK");
        PackedLanguage::test_rows(rows)
    }
    fn building() -> InspectionBuilding {
        InspectionBuilding {
            category: 0,
            category_position: 0,
            saved_slot: None,
            runtime_slot: Some(0),
            lot: [0; 4],
            height: 1,
            kind: 0,
            quality: 0,
            saved_business: None,
            initialized_business: Some(openmt2001::render_scene::SavedBusinessInspection {
                slot: 0,
                name_text_id: 100,
                record: [0; 0x220],
                owner_character: None,
                business_type: 0,
                account: openmt2001::economy::BusinessAccount {
                    cost_balance: 0.,
                    balance: 0.,
                },
            }),
            initialized_apartment: None,
            saved_owner_character: None,
            camera_entrance: None,
            bounds: [[0.; 3]; 8],
            center: [0.; 3],
            radius: 0.,
            translation: [0.; 3],
        }
    }
    #[test]
    fn peer_names_all_bytes_lengths_and_tokens_do_not_fail_proprietor_captions() {
        use crate::ui::peer_text_test as peer;
        let blocks = [Block {
            id: 0,
            name: "Block".into(),
            text_id: 2245,
            kind: 0,
            center: [0.; 2],
            size: [1.; 2],
            pavement_color: 0,
            flags: 0,
            street_sides: 0,
        }];
        let mut b = building();
        b.initialized_business.as_mut().unwrap().record[0xa] = 1;
        let mut fonts = crate::ui_text::case_zero_text::fixtures::fonts();
        fonts.fonts.get_mut(&fonts.current).unwrap().table = crate::ui::synthetic_text_font(5, 8);
        for map in [peer::alphabet(), (0..95).collect()] {
            let mut rows = language()
                .rows()
                .iter()
                .map(|r| r.to_vec())
                .collect::<Vec<_>>();
            rows[0] = map;
            let language = PackedLanguage::test_rows(rows);
            for name in peer::cases() {
                let _ = peer::received_snapshot(&name, 2);
                let mut player = [0; 0x1b8];
                let count = name.len().min(player.len() - 0x154);
                player[0x154..0x154 + count].copy_from_slice(&name[..count]);
                let glyphs = caption(
                    Some(
                        Hit {
                            category: 0,
                            building: Some(0),
                        }
                        .into(),
                    ),
                    &blocks,
                    std::slice::from_ref(&b),
                    &[player],
                    None,
                    &language,
                )
                .unwrap()
                .unwrap();
                layout(&fonts, &glyphs).unwrap();
            }
        }
    }

    #[test]
    fn owned_business_city_building_block_and_road_use_language_rows() {
        let language = language();
        let blocks = [Block {
            id: 0,
            name: "Heron Walk".into(),
            text_id: 2245,
            kind: 0,
            center: [0.; 2],
            size: [1.; 2],
            pavement_color: 0,
            flags: 0,
            street_sides: 0,
        }];
        let mut b = building();
        b.initialized_business.as_mut().unwrap().record[0xa] = 1;
        let mut player = [0; 0x1b8];
        player[0x154..0x157].copy_from_slice(b"ref");
        // Stale bytes past the actual terminator must never become the name.
        player[0x158..0x15c].copy_from_slice(b"Trap");
        let hit = Hit {
            category: 0,
            building: Some(0),
        };
        let decode = |bytes: Vec<u8>| bytes.into_iter().map(|b| b + 32).collect::<Vec<_>>();
        assert_eq!(
            decode(
                caption(
                    Some(hit.into()),
                    &blocks,
                    std::slice::from_ref(&b),
                    &[player],
                    None,
                    &language
                )
                .unwrap()
                .unwrap()
            ),
            b"ref - Kite stall"
        );
        b.initialized_business.as_mut().unwrap().record[0xa] = 0;
        b.initialized_business.as_mut().unwrap().name_text_id = 101;
        assert_eq!(
            decode(
                caption(
                    Some(hit.into()),
                    &blocks,
                    std::slice::from_ref(&b),
                    &[],
                    None,
                    &language
                )
                .unwrap()
                .unwrap()
            ),
            b"The Guild / Rope yard"
        );
        assert_eq!(
            decode(
                caption(
                    Some(
                        Hit {
                            building: None,
                            ..hit
                        }
                        .into()
                    ),
                    &blocks,
                    &[],
                    &[],
                    None,
                    &language
                )
                .unwrap()
                .unwrap()
            ),
            b"HERON WALK"
        );
        assert_eq!(
            caption(None, &blocks, &[], &[], None, &language).unwrap(),
            None
        );
        b.initialized_business = None;
        assert_eq!(
            caption(Some(hit.into()), &blocks, &[b], &[], None, &language).unwrap(),
            None
        );
    }
    #[test]
    fn business_caption_names_the_proprietor_or_the_city() {
        let language = language();
        let decode = |bytes: Vec<u8>| bytes.into_iter().map(|b| b + 32).collect::<Vec<_>>();
        assert_eq!(
            decode(business_caption(Some(b"Ivy Marlow"), 101, &language).unwrap()),
            b"Ivy Marlow - Rope yard"
        );
        assert_eq!(
            decode(business_caption(None, 100, &language).unwrap()),
            b"The Guild / Kite stall"
        );
    }
    #[test]
    fn descriptor_kinds_without_captions_use_engine_words_or_the_banked_row() {
        let mut rows = vec![(0..224).map(|i| i as u8).collect::<Vec<_>>(); 2];
        rows.resize(super::BANKED_ROW as usize, Vec::new());
        rows.push(b"banked row".to_vec());
        let language = PackedLanguage::test_rows(rows);
        let shown = |kind| {
            caption(
                Some(Target::Descriptor { kind, id: 7 }),
                &[],
                &[],
                &[],
                None,
                &language,
            )
            .unwrap()
        };
        for kind in [3, 5, 6, 12] {
            let own = openmt2001::engine_wording::descriptor_caption(kind).unwrap();
            assert_eq!(
                shown(kind),
                Some(own.iter().map(|b| b - 32).collect::<Vec<_>>()),
                "kind {kind}"
            );
        }
        assert_eq!(shown(super::BANKED_KIND), Some(b"banked row".to_vec()));
        assert_eq!(shown(1), None);
        assert_eq!(shown(2), None);
    }
    #[test]
    fn descriptor_kinds_use_the_supplied_captions() {
        let language = language();
        // Invented captions, one per captioned kind.
        let authored = [
            "Paper lantern",
            "Quiet harbour",
            "Copper kettle shed",
            "Willow",
            "Tin whistle",
        ];
        let captions = DescriptorCaptions {
            rows: authored.map(|text| text.as_bytes().to_vec()),
        };
        let shown = |kind, captions: Option<&DescriptorCaptions>| {
            caption(
                Some(Target::Descriptor { kind, id: 7 }),
                &[],
                &[],
                &[],
                captions,
                &language,
            )
            .unwrap()
        };
        for (kind, expected) in DescriptorCaptions::KINDS.into_iter().zip(authored) {
            assert_eq!(
                shown(kind, Some(&captions)),
                Some(expected.bytes().map(|b| b - 32).collect::<Vec<_>>()),
                "kind {kind}"
            );
        }
        assert_eq!(shown(1, Some(&captions)), None);
        assert_eq!(shown(2, Some(&captions)), None);
    }

    #[test]
    fn world_captions_wrap_and_use_the_shared_pointer_rectangle() {
        let mut fonts = crate::ui_text::case_zero_text::fixtures::fonts();
        // Uniform authored glyph metrics: 5 advance including gap, height8.
        for glyph in 0..=255 {
            crate::ui_text::case_zero_text::fixtures::set_metric(&mut fonts, glyph, 32, 6);
            crate::ui_text::case_zero_text::fixtures::set_metric(&mut fonts, glyph, 36, 8);
        }
        let glyphs = fonts.map(b"Short caption").unwrap();
        let (rows, size) = layout(&fonts, &glyphs).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(size[1], 10.);
        let b = super::super::rectangle([320, 200], size);
        assert_eq!(b[1], 233.);
        assert_eq!(b[3] - b[1], 14.);
        assert!((b[0] - (320. - (size[0] + 20.) / 2.)).abs() < 0.001);
        let glyphs = fonts
            .map(b"A long proprietor name with a long business name")
            .unwrap();
        let (_, size) = layout(&fonts, &glyphs).unwrap();
        assert!(size[1] >= 20.);
        assert!(size[0] <= 150.);
        let b = super::super::rectangle([639, 479], size);
        assert!(b[2] <= 640. && b[3] <= 480.);
    }
}
