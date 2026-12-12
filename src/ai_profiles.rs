//! Original character-specific switches used by valuation and candidate choice.
use crate::pe::PeImage;

const PROFILE: usize = 0x650;
const PROFILES: usize = 10;
/// Bytes the original keeps directly after the ten profiles, from 0x7fd218 up
/// to 0x7ff858: the two script block thresholds, the computer-player flag and
/// count, the 52 vacant-footprint ranges and the 52 by 45 business counts.
const FOLLOWING: usize = 0x10 + 52 * 8 + 52 * 45 * 4;
const FOOTPRINTS: usize = 0x10;
const COUNTS: usize = FOOTPRINTS + 52 * 8;
/// Length of a table that is followed by a copy of those bytes.
const EXTENDED: usize = PROFILES + FOLLOWING.div_ceil(PROFILE);

/// The characters' own profiles. During a computer player's turn the table is
/// longer than this; only `from_character`'s row reads may continue past it, so
/// every lookup of a character goes through here and keeps rejecting one the
/// original's table does not have.
pub(crate) fn characters(profiles: &[[u8; PROFILE]]) -> &[[u8; PROFILE]] {
    &profiles[..profiles.len().min(PROFILES)]
}

/// [`characters`] for a writer.
pub(crate) fn characters_mut(profiles: &mut [[u8; PROFILE]]) -> &mut [[u8; PROFILE]] {
    let count = profiles.len().min(PROFILES);
    &mut profiles[..count]
}

/// Current values of the data that follows the profiles.
pub(crate) struct Following<'a> {
    pub max_block_potential: i32,
    pub block_profit_threshold: i32,
    pub computer_players: u32,
    pub footprints: &'a [[i32; 2]; 52],
    pub counts: &'a [u32; 52 * 45],
}

/// Copies the ten profiles and places the following data directly after them,
/// for the length of one computer-player turn. Every write made to that data
/// during the turn must be repeated here with one of the `set_*` functions.
/// Returns `None` for anything but the complete table.
pub(crate) fn extend(
    profiles: &[[u8; PROFILE]],
    following: &Following<'_>,
) -> Option<Vec<[u8; PROFILE]>> {
    if profiles.len() != PROFILES {
        return None;
    }
    let mut extended = profiles.to_vec();
    extended.resize(EXTENDED, [0; PROFILE]);
    set_script_thresholds(
        &mut extended,
        following.max_block_potential,
        following.block_profit_threshold,
    );
    set_computer_players(&mut extended, following.computer_players);
    set_footprints(&mut extended, following.footprints);
    set_counts(&mut extended, following.counts);
    Some(extended)
}

/// The copy after the profiles, or `None` when the table has none.
fn following_mut(profiles: &mut [[u8; PROFILE]]) -> Option<&mut [u8]> {
    (profiles.len() == EXTENDED)
        .then(|| &mut profiles.as_flattened_mut()[PROFILES * PROFILE..][..FOLLOWING])
}

fn put_words(bytes: &mut [u8], words: impl IntoIterator<Item = u32>) {
    for (target, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        *target = word.to_le_bytes();
    }
}

///4d8170/4d8190 script writes.
pub(crate) fn set_script_thresholds(
    profiles: &mut [[u8; PROFILE]],
    max_block_potential: i32,
    block_profit_threshold: i32,
) {
    if let Some(bytes) = following_mut(profiles) {
        put_words(
            &mut bytes[..8],
            [max_block_potential as u32, block_profit_threshold as u32],
        );
    }
}

/// The flag byte (with its zero padding) and count written by 48cca0/4bbd20.
fn set_computer_players(profiles: &mut [[u8; PROFILE]], count: u32) {
    if let Some(bytes) = following_mut(profiles) {
        put_words(&mut bytes[8..FOOTPRINTS], [u32::from(count != 0), count]);
    }
}

pub(crate) fn set_footprints(profiles: &mut [[u8; PROFILE]], footprints: &[[i32; 2]; 52]) {
    if let Some(bytes) = following_mut(profiles) {
        put_words(
            &mut bytes[FOOTPRINTS..COUNTS],
            footprints.as_flattened().iter().map(|&value| value as u32),
        );
    }
}

pub(crate) fn set_counts(profiles: &mut [[u8; PROFILE]], counts: &[u32; 52 * 45]) {
    if let Some(bytes) = following_mut(profiles) {
        put_words(&mut bytes[COUNTS..], counts.iter().copied());
    }
}

/// A read view with `counts` current, for a caller that holds only a shared
/// table while it changes the counts.
pub(crate) fn with_counts<'a>(
    profiles: &'a [[u8; PROFILE]],
    counts: &[u32; 52 * 45],
) -> std::borrow::Cow<'a, [[u8; PROFILE]]> {
    let mut view = std::borrow::Cow::Borrowed(profiles);
    if profiles.len() == EXTENDED {
        set_counts(view.to_mut(), counts);
    }
    view
}

/// The native profiles form one contiguous array at 0x7f92f8. The offer-history
/// store 469850 for category 43 with no partner (-1) overwrites player+13f4 (the
/// difficulty row), so subsequent row reads reach past the character's own
/// profile: into the following characters and, from the last slots, into the
/// live data after the table. Return that backing memory from the character's
/// profile to the end of what is held.
pub(crate) fn from_character(profiles: &[[u8; PROFILE]], character: usize) -> Option<&[u8]> {
    let (slots, end) = if profiles.len() == EXTENDED {
        (PROFILES, PROFILES * PROFILE + FOLLOWING)
    } else {
        (profiles.len(), profiles.len() * PROFILE)
    };
    (character < slots).then(|| &profiles.as_flattened()[character * PROFILE..end])
}

///47ce10. Signed additive amount, including the original zero default.
pub fn adjustment(character: u32) -> i32 {
    crate::gameplay_values::ai::CHARACTER_ADJUSTMENTS
        .get(character as usize)
        .copied()
        .unwrap_or(0)
}
///47d110. Original character preference used by candidate and auction scoring.
pub fn preferred_tier(character: u32) -> i32 {
    crate::gameplay_values::ai::CHARACTER_PREFERRED_TIERS
        .get(character as usize)
        .copied()
        .unwrap_or(0)
}
///47d170. Multiplier for the retained loan term query.
pub fn loan_multiplier(character: u32) -> i32 {
    crate::gameplay_values::ai::CHARACTER_LOAN_MULTIPLIERS
        .get(character as usize)
        .copied()
        .unwrap_or(0)
}
///47d250. Signed additive amount in the original budget calculations.
pub fn reserve(character: u32) -> i32 {
    crate::gameplay_values::ai::CHARACTER_RESERVES
        .get(character as usize)
        .copied()
        .unwrap_or(0)
}

///The original switch returns a PE f32 constant without arithmetic. Unknown
///characters select the routine's fallback, while unknown routines are
///unsupported.
pub fn factor(image: &PeImage<'_>, address: u32, character: u32) -> Result<f32, String> {
    use crate::game_data::ai_behaviour::{PROFILE_FACTORS, ProfileFactor as F};
    let routine = match address {
        0x47ce90 => F::F47ce90,
        0x47cf00 => F::F47cf00,
        0x47cf90 => F::F47cf90,
        0x47d010 => F::F47d010,
        0x47d090 => F::F47d090,
        0x47d1d0 => F::F47d1d0,
        0x47d360 => F::F47d360,
        _ => return Err(format!("AI profile factor {address:08x} is unbound")),
    };
    Ok(image.item(PROFILE_FACTORS)?.factor(routine, character))
}
#[test]
#[ignore = "requires original AI profile capture and executable"]
fn matches_native_profiles() {
    use crate::player_manager::word;
    let d = std::fs::read(crate::fixtures::path("NATIVE_AI_PROFILES")).unwrap();
    let exe = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let image = PeImage::parse(&exe).unwrap();
    assert_eq!(&d[..8], b"MTAIPR01");
    assert_eq!(word(&d, 8), 0x37f);
    assert_eq!(d.len(), 16 + word(&d, 12) as usize * 12);
    for c in d[16..].as_chunks::<12>().0 {
        let a = word(c, 0);
        let character = word(c, 4);
        let actual = match a {
            0x47ce10 => adjustment(character) as u32,
            0x47d110 => preferred_tier(character) as u32,
            0x47d170 => loan_multiplier(character) as u32,
            0x47d250 => reserve(character) as u32,
            _ => factor(&image, a, character).unwrap().to_bits(),
        };
        assert_eq!(actual, word(c, 8), "routine {a:08x}, character {character}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(bytes: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn last_slot_view_continues_into_the_following_data() {
        let profiles = [[0; PROFILE]; PROFILES];
        let mut footprints = [[0; 2]; 52];
        footprints[0] = [99, 0];
        footprints[51] = [4, 36];
        let mut counts = [0; 52 * 45];
        counts[0] = 3;
        counts[52 * 45 - 1] = u32::MAX;
        let mut table = extend(
            &profiles,
            &Following {
                max_block_potential: -2,
                block_profit_threshold: 7,
                computer_players: 4,
                footprints: &footprints,
                counts: &counts,
            },
        )
        .unwrap();

        // The data starts where the tenth profile ends, 0x7fd218.
        let after = |table: &[[u8; PROFILE]], address: usize| {
            let view = from_character(table, 9).unwrap();
            word(view, PROFILE + address - 0x7fd218)
        };
        assert_eq!(after(&table, 0x7fd218), -2i32 as u32);
        assert_eq!(after(&table, 0x7fd21c), 7);
        assert_eq!(after(&table, 0x7fd220), 1);
        assert_eq!(after(&table, 0x7fd224), 4);
        assert_eq!(after(&table, 0x7fd228), 99);
        assert_eq!(after(&table, 0x7fd3c4), 36);
        assert_eq!(after(&table, 0x7fd3c8), 3);
        assert_eq!(after(&table, 0x7ff854), u32::MAX);
        // Nothing past the last count is made up, and no further character
        // appears.
        assert_eq!(from_character(&table, 9).unwrap().len(), PROFILE + 0x2640);
        assert_eq!(
            from_character(&table, 0).unwrap().len(),
            PROFILES * PROFILE + 0x2640
        );
        assert!(from_character(&table, 10).is_none());
        // Nor do the lookups of a character's own profile.
        assert!(table.len() > PROFILES);
        assert_eq!(characters(&table).len(), PROFILES);
        assert_eq!(characters_mut(&mut table).len(), PROFILES);

        // Writes repeated during a turn are visible to the next read.
        counts[0] = 4;
        footprints[0] = [1, 6];
        set_counts(&mut table, &counts);
        set_footprints(&mut table, &footprints);
        set_script_thresholds(&mut table, 5, 6);
        assert_eq!(after(&table, 0x7fd3c8), 4);
        assert_eq!(after(&table, 0x7fd22c), 6);
        assert_eq!(after(&table, 0x7fd218), 5);
        counts[0] = 9;
        assert_eq!(after(&with_counts(&table, &counts), 0x7fd3c8), 9);
        assert_eq!(after(&table, 0x7fd3c8), 4);
    }

    #[test]
    fn a_table_without_the_following_data_is_left_alone() {
        let mut profiles = [[0; PROFILE]; PROFILES];
        set_counts(&mut profiles, &[1; 52 * 45]);
        assert_eq!(profiles, [[0; PROFILE]; PROFILES]);
        assert_eq!(from_character(&profiles, 9).unwrap().len(), PROFILE);
        assert!(from_character(&profiles, 10).is_none());
        assert!(matches!(
            with_counts(&profiles, &[1; 52 * 45]),
            std::borrow::Cow::Borrowed(_)
        ));
    }

    #[test]
    fn character_tables_match_gameplay_values_and_default_to_zero() {
        use crate::gameplay_values::ai::{
            CHARACTER_ADJUSTMENTS, CHARACTER_LOAN_MULTIPLIERS, CHARACTER_PREFERRED_TIERS,
            CHARACTER_RESERVES,
        };
        for character in 0..PROFILES {
            let id = character as u32;
            assert_eq!(adjustment(id), CHARACTER_ADJUSTMENTS[character]);
            assert_eq!(preferred_tier(id), CHARACTER_PREFERRED_TIERS[character]);
            assert_eq!(loan_multiplier(id), CHARACTER_LOAN_MULTIPLIERS[character]);
            assert_eq!(reserve(id), CHARACTER_RESERVES[character]);
        }
        assert_eq!(adjustment(PROFILES as u32), 0);
        assert_eq!(preferred_tier(PROFILES as u32), 0);
        assert_eq!(loan_multiplier(PROFILES as u32), 0);
        assert_eq!(reserve(PROFILES as u32), 0);
    }
}
