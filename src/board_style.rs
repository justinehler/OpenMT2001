//! District material settings from the original539780/539784 tables and board.prm.
//! Parsing and application are pure; the host supplies the original source text.
use crate::content_path::ContentPath as _;
use crate::{board::Board, pe::PeImage};
use std::path::{Path, PathBuf};

/// The board folder 4c2880 falls back to when none is installed or chosen.
pub const DEFAULT_BOARD: &str = "usa";

/// A board's folder under the installer, holding `board.prm` and its language.
pub fn board_directory(installer: &Path, name: &str) -> PathBuf {
    installer
        .content_join("Standard/fonts/board")
        .content_join(name)
}

/// The board folder that goes with a game copy's language folder (`ger`,
/// `f`, ...), or `None` when the language has no board of its own (Italian
/// and anything unknown). Spanish has two boards; Madrid is the default.
pub fn board_for_language(code: &str) -> Option<&'static str> {
    Some(match code.to_ascii_lowercase().as_str() {
        "dan" => "dan",
        "f" => "f",
        "fin" => "fin",
        "gb" => "gb",
        "ger" => "ger",
        "hol" => "hol",
        "nor" => "nor",
        "spa" => "spa_mad",
        "swe" => "swe",
        "usa" => "usa",
        _ => return None,
    })
}

/// The board to start a copy with when nothing else says: the one for its
/// language folder, if that board is installed. Never reads the player's
/// choice or the registry; callers decide whether those come first.
pub fn board_for_language_folder(installer: &Path, language: &Path) -> Option<&'static str> {
    let board = board_for_language(language.file_name()?.to_str()?)?;
    board_directory(installer, board)
        .content_join("tycoon.bin")
        .is_file()
        .then_some(board)
}

/// The board the original installer recorded (`DefaultBoard`), when this
/// machine has it and it is not empty. Only Windows has such a value.
pub fn registered_default_board() -> Option<Vec<u8>> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Registry::{
            HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6432KEY, RRF_ZEROONFAILURE,
            RegGetValueA,
        };
        let mut value = [0u8; 128];
        let mut length = value.len() as u32;
        // Read-only, bounded REG_SZ query; all pointers live through the call.
        let result = unsafe {
            RegGetValueA(
                HKEY_LOCAL_MACHINE,
                c"Software\\Infogrames Interactive\\Monopoly Tycoon"
                    .as_ptr()
                    .cast(),
                c"DefaultBoard".as_ptr().cast(),
                RRF_RT_REG_SZ | RRF_ZEROONFAILURE | RRF_SUBKEY_WOW6432KEY,
                std::ptr::null_mut(),
                value.as_mut_ptr().cast(),
                &mut length,
            )
        };
        let end = value.iter().position(|b| *b == 0).unwrap_or(value.len());
        if result == 0 && end > 0 {
            return Some(value[..end].to_vec());
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Style {
    names: [String; 12],
    category_kinds: [u8; 52],
    pub pavement: [u32; 12],
    pub text: [u32; 12],
}

impl Style {
    /// The original tables with the board's `board.prm` applied.
    pub fn load(image: &PeImage<'_>, board_directory: &Path) -> Result<Self, String> {
        let mut style = Self::from_v14(image)?;
        let source = std::fs::read_to_string(board_directory.content_join("board.prm"))
            .map_err(|e| e.to_string())?;
        style.apply_source(&source)?;
        Ok(style)
    }
    pub fn from_v14(image: &PeImage<'_>) -> Result<Self, String> {
        let data = image.world_board_styles()?;
        Ok(Self {
            names: data.names,
            category_kinds: data.category_districts,
            pavement: data.pavement,
            text: data.text,
        })
    }

    /// Apply supported original commands in file order. Repeated entries win
    /// last, as436ba0/436e70 overwrite the palette and existing object colors.
    /// Validation errors are asset admission errors, not native UI diagnostics.
    pub fn apply_source(&mut self, source: &str) -> Result<(), String> {
        for line in source.lines() {
            let fields = line
                .split("//")
                .next()
                .unwrap()
                .split_whitespace()
                .collect::<Vec<_>>();
            let Some(command) = fields.first() else {
                continue;
            };
            let is_text = command.eq_ignore_ascii_case("DistrictTextColour");
            if !is_text && !command.eq_ignore_ascii_case("DistrictColour") {
                continue;
            }
            if fields.len() != 5 {
                return Err("original district color requires a name and three channels".into());
            }
            let district = self
                .names
                .iter()
                .position(|name| name.eq_ignore_ascii_case(fields[1]))
                .ok_or("original district color has an unknown district")?;
            let channel = |i: usize| {
                fields[i]
                    .parse::<i32>()
                    .map_err(|_| "original district color channel is not an integer".to_owned())
            };
            let [red, green, blue] = [channel(2)?, channel(3)?, channel(4)?];
            //436d59..436d6d (and437033): arithmetic packing, not channel
            //clamping or independent bitwise OR. Valid source channels are0..255.
            let color = red
                .wrapping_sub(256)
                .wrapping_shl(8)
                .wrapping_add(green)
                .wrapping_shl(8)
                .wrapping_add(blue) as u32;
            if is_text {
                self.text[district] = color;
            } else {
                self.pavement[district] = color;
            }
        }
        Ok(())
    }

    pub fn apply_board(&self, board: &mut Board) -> Result<(), String> {
        self.apply_blocks(&mut board.blocks)
    }

    ///436d8d propagates the palette to every native category, including the
    ///inactive geometry slots40/45. No ownership or membership field is changed.
    pub fn apply_categories(&self, categories: &mut [[u8; 380]; 52]) {
        for (category, &kind) in categories.iter_mut().zip(&self.category_kinds) {
            category[0x94..0x98].copy_from_slice(&self.pavement[usize::from(kind)].to_le_bytes());
        }
    }

    pub fn apply_blocks(&self, blocks: &mut [crate::board::Block]) -> Result<(), String> {
        for block in blocks {
            block.pavement_color = *self
                .pavement
                .get(block.kind as usize)
                .ok_or("original block district is outside the style table")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_folder_maps_to_one_board_and_italian_to_none() {
        for (language, board) in [
            ("dan", "dan"),
            ("f", "f"),
            ("fin", "fin"),
            ("gb", "gb"),
            ("ger", "ger"),
            ("hol", "hol"),
            ("nor", "nor"),
            ("spa", "spa_mad"),
            ("swe", "swe"),
            ("usa", "usa"),
            ("Ger", "ger"),
        ] {
            assert_eq!(board_for_language(language), Some(board), "{language}");
        }
        for language in ["ita", "", "ger/", "invented-region"] {
            assert_eq!(board_for_language(language), None, "{language}");
        }
        // The default board is the US one, as before.
        assert_eq!(board_for_language("usa"), Some(DEFAULT_BOARD));
    }

    #[test]
    #[ignore = "requires original PE and native24 board-style command observations"]
    fn original_board_style_commands() {
        let executable = std::fs::read(crate::fixtures::path("EXE")).unwrap();
        let image = PeImage::parse(&executable).unwrap();
        let board = Board::from_v14(&image).unwrap();
        let mut style = Style::from_v14(&image).unwrap();
        let parameters = crate::fixtures::path("PARAMETERS");
        let source = std::fs::read_to_string(
            parameters
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("Standard/fonts/board/usa/board.prm"),
        )
        .unwrap();
        let lines = source
            .lines()
            .filter(|line| {
                let command = line.split_whitespace().next().unwrap_or("");
                command.eq_ignore_ascii_case("DistrictColour")
                    || command.eq_ignore_ascii_case("DistrictTextColour")
            })
            .collect::<Vec<_>>();
        assert_eq!(lines.len(), 24);
        let bytes = std::fs::read(crate::fixtures::path("NATIVE_BOARD_STYLE")).unwrap();
        assert_eq!(&bytes[..8], b"MTBSTY01");
        assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 0x037f);
        assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 24);
        assert_eq!(bytes.len(), 16 + 24 * 32);
        for (case, record) in bytes[16..].as_chunks::<32>().0.iter().enumerate() {
            let word = |i: usize| u32::from_le_bytes(record[i * 4..i * 4 + 4].try_into().unwrap());
            let district = word(1) as usize;
            style.apply_source(lines[case]).unwrap();
            let actual = if word(0) == 0 {
                style.pavement[district]
            } else {
                style.text[district]
            };
            assert_eq!(actual, word(5), "original command case{case}");
            let membership = u64::from_le_bytes(record[24..32].try_into().unwrap());
            let mut categories = [[0xa5; 380]; 52];
            style.apply_categories(&mut categories);
            for (id, category) in categories.iter().enumerate() {
                assert_eq!(&category[..0x94], &[0xa5; 0x94]);
                assert_eq!(&category[0x98..], &[0xa5; 380 - 0x98]);
                if word(0) == 0 && membership & (1 << id) != 0 {
                    assert_eq!(
                        u32::from_le_bytes(category[0x94..0x98].try_into().unwrap()),
                        word(5),
                        "original category propagation case{case}, slot{id}"
                    );
                }
            }
            for block in &board.blocks {
                assert_eq!(
                    membership & (1 << block.id) != 0,
                    block.kind as usize == district,
                    "original command case{case}, active block{}",
                    block.id
                );
            }
        }
        // The native supplied source repeats Ventnor TextColour; black wins.
        assert_eq!(style.text[6], 0xff000000);
        assert_eq!(style.pavement[6], 0xfff9f400);
    }
}
