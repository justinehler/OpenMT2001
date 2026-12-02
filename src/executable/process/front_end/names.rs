//! Resource names the front end asks for. Their positions differ between
//! versions and several are referred to only from code that differs too, so a
//! name is located by its spelling: a whole terminated string on a pool
//! boundary of an initialized data section. Family ordinals also feed the
//! numeric activation-preload plan in gameplay_values::audio.
use std::collections::BTreeSet;

use super::add;
use crate::{
    executable::raw_pe::RawPe,
    game_data::{Absence, ItemKey, StoreBuilder, front_end::*},
};

const AUCTION: &[&str] = &[
    "ambi_any_build_hospitalbeep.wav",
    "auction\\dynam_auctioncounter.wav",
];
const ERA: &[&str] = &[
    "music_30s.wma",
    "music_40s.wma",
    "music_50s.wma",
    "music_60s.wma",
    "music_70s.wma",
    "music_80s.wma",
    "music_90s.wma",
    "music_intro.wma",
    "presixoclock.wav",
];
const RESULT: &[&str] = &["music_winner.wma", "music_loser.wma"];
const TRANSPORT: &[&str] = &[
    "wavcrash2.wav",
    "Block_Sounds\\ambi_factory_1.wav",
    "Block_Sounds\\SchoolPlayground.wav",
    "block_sounds//ambi_park_1.wav",
    "block_sounds//ambi_park_2.wav",
    "block_sounds//owl6.wav",
    "ambi_any_traff_trainmotion30.wav",
    "spot_any_train_toot30.wav",
    "ambi_day_traff_busycity.wav",
    "motor2.wav",
    "ambi_day_peop_busycity.wav",
    "ambi_any_traff_carengine006.wav",
    "air.wav",
    "shipengine.wav",
    "shiphorn.wav",
    "oceanlin.wav",
    "cranestart.wav",
    "craneend.wav",
    "cranelift.wav",
    "craneloop.wav",
    "ambi_any_altbuild_scaffold.wav",
    "rand_any_altbuild_saw.wav",
    "rand_any_altbuild_hammer002.wav",
];
const GAMEPLAY: &[&str] = &[
    "weaponfired.wav",
    "spell.wav",
    "auction\\auctionmurmer.wav",
    "auction\\%s",
    "auction\\ambi_any_applausehigh.wav",
    "Positivepluck.wav",
    "Negativeboing.wav",
    "launch1.wav",
    "echosingle.wav",
    "echocrackle.wav",
    "launch2.wav",
    "launchwhistle.wav",
    "spot_any_buy.wav",
    "spot_any_sell.wav",
    "spot_any_ui_lightclick.wav",
];
const FAMILIES: &[(ItemKey<ResourceNames>, &str, &[&str])] = &[
    (AUCTION_EFFECT_NAMES, "Auction sounds", AUCTION),
    (ERA_MUSIC_NAMES, "Era music", ERA),
    (RESULT_MUSIC_NAMES, "Result music", RESULT),
    (TRANSPORT_EFFECT_NAMES, "City sounds", TRANSPORT),
    (GAMEPLAY_EFFECT_NAMES, "Gameplay sound effects", GAMEPLAY),
];

pub(super) fn extract_named(raw: &RawPe<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    // Cache identity preserves the distinct legacy spelling. Admit it only
    // when that exact terminated name exists in the supplied executable.
    let aliases: Vec<_> = TRANSPORT
        .iter()
        .map(|name| name.to_ascii_lowercase().replace('\\', "//"))
        .collect();
    let wanted = FAMILIES
        .iter()
        .flat_map(|(_, _, names)| names.iter().map(|name| name.as_bytes()))
        .chain(aliases.iter().map(String::as_bytes))
        .collect();
    let found = present(raw, &wanted);
    for &(key, feature, names) in FAMILIES {
        let value = found
            .as_ref()
            .map_err(|reason| *reason)
            .and_then(|found| family(found, names));
        add(builder, key, feature, value)?;
    }
    let preloads = found
        .as_ref()
        .map_err(|reason| *reason)
        .and_then(|found| preload_family(found, &aliases));
    add(
        builder,
        PRELOAD_EFFECT_NAMES,
        "Cached sound preloads",
        preloads,
    )?;
    Ok(())
}

fn preload_family(found: &BTreeSet<&[u8]>, aliases: &[String]) -> Result<ResourceNames, Absence> {
    crate::gameplay_values::audio::CACHED_SAMPLE_PRELOAD_ORDINALS
        .iter()
        .map(|&[family, index]| {
            let name = match family {
                0 => AUCTION.get(index).copied(),
                1 => TRANSPORT.get(index).copied(),
                2 => GAMEPLAY.get(index).copied(),
                3 => aliases.get(index).map(String::as_str),
                _ => None,
            }
            .ok_or(Absence::Malformed)?;
            found
                .contains(name.as_bytes())
                .then(|| name.to_owned())
                .ok_or(Absence::Missing)
        })
        .collect::<Result<Vec<_>, _>>()
        .map(ResourceNames)
}

/// A family is complete or absent: its consumer loads all of its files.
fn family(found: &BTreeSet<&[u8]>, names: &[&str]) -> Result<ResourceNames, Absence> {
    names
        .iter()
        .map(|name| {
            found
                .contains(name.as_bytes())
                .then(|| (*name).to_owned())
                .ok_or(Absence::Missing)
        })
        .collect::<Result<_, _>>()
        .map(ResourceNames)
}

/// Which of the `wanted` names the file holds.
pub(super) fn present<'a>(
    raw: &RawPe<'_>,
    wanted: &BTreeSet<&'a [u8]>,
) -> Result<BTreeSet<&'a [u8]>, Absence> {
    const EXECUTE: u32 = 0x2000_0000;
    let longest = wanted.iter().map(|name| name.len()).max().unwrap_or(0);
    let mut found = BTreeSet::new();
    for section in raw
        .sections()
        .iter()
        .filter(|section| section.characteristics & EXECUTE == 0)
    {
        let bytes = raw.file_at(section.raw).map_err(|_| Absence::Malformed)?;
        // Section addresses are page aligned, so offsets keep the alignment.
        for at in (0..bytes.len()).step_by(4) {
            let rest = &bytes[at..];
            if let Some(end) = rest.iter().take(longest + 1).position(|&byte| byte == 0)
                && let Some(&name) = wanted.get(&rest[..end])
            {
                found.insert(name);
            }
        }
    }
    Ok(found)
}
