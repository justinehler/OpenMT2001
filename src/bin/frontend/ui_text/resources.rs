//! Process-retained native4c1380 text resources, not a panel/World owner.
//! No native addresses are manufactured from modern allocations. Page ordinals
//! identify records in the selected archive collection, not native handles.
use super::case_zero_text::{
    ErrorWord, FontData, Fonts, Group, Literals, ScratchByte, SelectorState,
};
use openmt2001::content_path::ContentPath as _;
use openmt2001::{
    archive::ArchiveIndex,
    font::Font,
    pe::PeImage,
    texture::{TextureRecord, TextureSet},
};
use std::{
    collections::BTreeMap,
    fs,
    ops::Range,
    path::{Path, PathBuf},
};

// The packed language table parser is library code (#99).
pub use openmt2001::packed_language::PackedLanguage;

#[derive(Debug)]
pub struct TableSource {
    pub slot: u32,
    pub native_stem: Vec<u8>,
    pub path: PathBuf,
    pub count: u32,
    pub owned: bool,
}
#[derive(Debug)]
pub struct PageSource {
    pub slot: u32,
    pub page: usize,
    pub ordinal: usize,
    pub record: Range<usize>,
}
#[derive(Debug)]
pub struct FontPages {
    pub name: String,
    pub archive_range: Range<usize>,
    pub bytes: Vec<u8>,
    pub records: Vec<PageSource>,
}
impl FontPages {
    pub fn parse(
        name: String,
        archive_range: Range<usize>,
        bytes: Vec<u8>,
    ) -> Result<Self, String> {
        let parsed = TextureSet::parse(&bytes).map_err(|e| format!("{name}: {e}"))?;
        if parsed.textures.len() < 12 {
            return Err(format!("{name}: twelve selected font pages required"));
        }
        let mut records = Vec::new();
        let mut at = 4usize;
        for (ordinal, record) in parsed.textures.iter().enumerate() {
            let end = at
                .checked_add(56)
                .and_then(|n| n.checked_add(record.texels.len()))
                .ok_or("font page range overflow")?;
            if ordinal < 12 {
                records.push(PageSource {
                    slot: (ordinal / 2) as u32,
                    page: ordinal % 2,
                    ordinal,
                    record: at..end,
                });
            }
            at = end;
        }
        Ok(Self {
            name,
            archive_range,
            bytes,
            records,
        })
    }
    pub fn page(&self, slot: u32, page: usize) -> Result<TextureRecord<'_>, String> {
        let selected = self
            .records
            .iter()
            .find(|r| r.slot == slot && r.page == page)
            .ok_or("selected font page absent")?;
        TextureSet::parse(&self.bytes)
            .map_err(|e| e.to_string())?
            .textures
            .get(selected.ordinal)
            .cloned()
            .ok_or_else(|| "selected font record absent".into())
    }
}
/// Move-only process owner. Internal snapshots are transaction-local only.
/// No Clone implementation and no move-out manager API: panels borrow it.
#[derive(Debug)]
pub struct UiTextResources {
    pub construction_identity: super::ResourceIdentity,
    manager: Box<Fonts>,
    pub literals: Literals,
    pub tables: Vec<TableSource>,
    pub pages: FontPages,
    pub language_stem: PathBuf,
    pub native_language_stem: Vec<u8>,
    pub board_stem: Option<PathBuf>,
    board_format: Option<Vec<u8>>,
}
impl UiTextResources {
    pub fn fonts(&self) -> &Fonts {
        &self.manager
    }
    pub fn table(&self, slot: u32) -> Result<&[u8], String> {
        self.manager
            .fonts
            .get(&slot)
            .map(|f| f.table.as_slice())
            .ok_or_else(|| format!("shared font{slot} table absent"))
    }
    pub fn surfaces(&self, slot: u32) -> Result<Vec<crate::ui::Surface>, String> {
        (0..2)
            .map(|page| {
                self.pages
                    .page(slot, page)
                    .map(|record| crate::ui::Surface::from_cached_texture(&record))
            })
            .collect()
    }
    pub fn fonts_mut(&mut self) -> &mut Fonts {
        &mut self.manager
    }
    pub fn load(
        executable: &[u8],
        installer: &Path,
        language: &Path,
        index: &ArchiveIndex,
        archive: &[u8],
    ) -> Result<Self, String> {
        Self::load_from_image(
            &PeImage::parse(executable)?,
            installer,
            language,
            index,
            archive,
        )
    }
    pub fn load_from_image(
        pe: &PeImage<'_>,
        installer: &Path,
        language: &Path,
        index: &ArchiveIndex,
        archive: &[u8],
    ) -> Result<Self, String> {
        //640 is the admitted frontend coordinate domain; other resolution
        //selection requires the actual display-width producer, not a fallback.
        let data = pe.game_data()?;
        let paths = data
            .get(openmt2001::game_data::process::FONT_PATHS)
            .map_err(|error| error.to_string())?;
        let name = paths.collections[0].clone();
        let name = String::from_utf8(name).map_err(|_| "font collection path is not ASCII")?;
        let entry = index
            .find(&name)
            .ok_or_else(|| format!("missing shared font collection {name}"))?;
        let first = usize::try_from(entry.offset).map_err(|_| "font archive offset")?;
        let last = usize::try_from(
            entry
                .offset
                .checked_add(entry.length)
                .ok_or("font archive range overflow")?,
        )
        .map_err(|_| "font archive end")?;
        let bytes = archive
            .get(first..last)
            .ok_or("shared font collection archive range")?
            .to_vec();
        let pages = FontPages::parse(name, first..last, bytes)?;
        let selected = language
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("selected language directory absent/non-UTF8")?;
        let native_language_stem = expand_one(&paths.language_format, selected.as_bytes())?;
        let language_stem = language.content_join("tycoon");
        let packed = PackedLanguage::load(&language_stem)?;
        let mut scratch = vec![ScratchByte::Unwritten; 1024];
        write_filename(&mut scratch, &native_language_stem, b".off")?;
        write_filename(&mut scratch, &native_language_stem, b".bin")?;
        let mut fonts = BTreeMap::new();
        let mut tables = Vec::new();
        for (slot, native_stem) in paths.table_stems.iter().cloned().enumerate() {
            let filename = native_stem
                .rsplit(|&b| b == b'\\')
                .next()
                .ok_or("font stem absent")?;
            let filename = format!(
                "{}.tab",
                std::str::from_utf8(filename).map_err(|_| "font filename not ASCII")?
            );
            let path = case_file(&installer.content_join("Standard/fonts"), &filename)?;
            let table =
                fs::read(&path).map_err(|e| format!("font{slot} {}: {e}", path.display()))?;
            Font::parse(&table).map_err(|e| format!("font{slot} {}: {e}", path.display()))?;
            let count = u32::from_le_bytes(table[..4].try_into().unwrap());
            tables.push(TableSource {
                slot: slot as u32,
                native_stem,
                path,
                count,
                owned: true,
            });
            fonts.insert(
                slot as u32,
                FontData {
                    table,
                    baseline: 0,
                    scale: 1.,
                },
            );
        }
        //Static selector cache/counters are actual PE process-image products.
        //They are not fields of the newly allocated unknown manager heap.
        let selector = selector_birth(pe)?;
        let manager = Fonts {
            fonts,
            language: packed,
            current: 0,
            gap: -1,
            line_mode: 1,
            scratch,
            formatted: empty_group(),
            temporary: empty_group(),
            error: ErrorWord::Unknown,
            selector,
            context: u32::MAX,
            glyph_callback: 0x4554e0,
            ready_callback: 0,
            four_callback: 0,
            pair: [2243, 2244],
            tail: Some(2245),
        };
        Ok(Self {
            construction_identity: super::ResourceIdentity::new(),
            manager: Box::new(manager),
            literals: Literals::from_pe(pe)?,
            tables,
            pages,
            language_stem,
            native_language_stem,
            board_stem: None,
            board_format: match data.get(openmt2001::game_data::process::BOARD_FONT_PATH) {
                Ok(value) => Some(value.format.clone()),
                Err(error)
                    if matches!(
                        error.reason,
                        openmt2001::game_data::Absence::Uncatalogued
                            | openmt2001::game_data::Absence::UnsupportedSchema
                    ) =>
                {
                    return Err(error.to_string());
                }
                Err(_) => None,
            },
        })
    }
    ///4922e0 replaces the selected board suffix atomically in the process owner.
    pub fn install_usa_board(&mut self, executable: &[u8], installer: &Path) -> Result<(), String> {
        self.install_board(
            executable,
            installer,
            crate::board_selection::Name::default(),
        )
    }
    pub fn install_board(
        &mut self,
        _executable: &[u8],
        installer: &Path,
        name: crate::board_selection::Name,
    ) -> Result<(), String> {
        let path = name.directory(installer).content_join("tycoon");
        if self.board_stem.as_ref() == Some(&path) {
            return Ok(());
        }
        let board = PackedLanguage::load_board(&path)?;
        let native = self
            .board_format
            .as_ref()
            .map(|format| expand_one(format, name.as_str().as_bytes()))
            .transpose()?;
        let mut language = self.manager.language.clone();
        language.overlay(2242, &board)?;
        let mut scratch = self.manager.scratch.clone();
        if let Some(native) = native {
            write_filename(&mut scratch, &native, b".bin")?;
            write_filename(&mut scratch, &native, b".off")?;
        } else {
            // The actual board bank still loads. Its unavailable native path
            // preimage is unknown rather than the previous language filename.
            scratch.fill(ScratchByte::Unwritten);
        }
        self.manager.language = language;
        self.manager.scratch = scratch;
        self.board_stem = Some(path);
        Ok(())
    }
}
fn selector_birth(pe: &PeImage<'_>) -> Result<SelectorState, String> {
    let data = pe.game_data()?;
    match data.get(openmt2001::game_data::process::FONT_SELECTOR) {
        Ok(birth) => Ok(SelectorState {
            source_available: true,
            cached: birth.cached,
            pending: birth.pending,
            notify: 0,
        }),
        Err(error) => {
            use openmt2001::game_data::Absence;
            match error.reason {
                Absence::Missing
                | Absence::Ambiguous
                | Absence::Malformed
                | Absence::DependencyMissing => {
                    // Preserve the named absence and its once-per-feature notice.
                    // Disable the cache instead of guessing source initialization;
                    // font selection uses the registered manager directly.
                    Ok(SelectorState {
                        source_available: false,
                        cached: 0,
                        pending: [0; 2],
                        notify: 0,
                    })
                }
                _ => Err(error.to_string()),
            }
        }
    }
}

pub(crate) fn empty_group() -> Group {
    Group {
        bytes: Vec::new(),
        offsets: Vec::new(),
        count: 0,
    }
}
pub(crate) fn write_filename(
    scratch: &mut [ScratchByte],
    stem: &[u8],
    extension: &[u8],
) -> Result<(), String> {
    let n = stem
        .len()
        .checked_add(extension.len())
        .and_then(|n| n.checked_add(1))
        .ok_or("manager filename overflow")?;
    if n > scratch.len() {
        return Err("manager filename exceeds native1024 scratch".into());
    }
    for (i, byte) in stem
        .iter()
        .chain(extension)
        .copied()
        .chain(std::iter::once(0))
        .enumerate()
    {
        scratch[i] = ScratchByte::Byte(byte);
    }
    Ok(())
}
pub fn expand_one(format: &[u8], value: &[u8]) -> Result<Vec<u8>, String> {
    let at = format
        .windows(2)
        .position(|b| b == b"%s")
        .ok_or("native language path lacks selected-language placeholder")?;
    if format[..at].contains(&b'%')
        || format[at + 2..].contains(&b'%')
        || value.iter().any(|&b| matches!(b, b'/' | b'\\' | 0 | b'%'))
    {
        return Err("unsupported native language path format/selection".into());
    }
    Ok([&format[..at], value, &format[at + 2..]].concat())
}
fn case_file(directory: &Path, name: &str) -> Result<PathBuf, String> {
    openmt2001::content_path::entry(directory, name)
        .map_err(|e| format!("{}: {e}", directory.display()))?
        .ok_or_else(|| {
            format!(
                "required font table {name} absent in {}",
                directory.display()
            )
        })
}

#[cfg(test)]
mod named_selector_tests {
    use super::*;
    use openmt2001::game_data::{
        Absence, Requirement, SourceId, StoreBuilder,
        process::{FONT_SELECTOR, FontSelector},
    };

    #[test]
    fn retained_font_birth_wins_over_an_unrelated_source_image() {
        let mut builder = StoreBuilder::new(Default::default());
        builder
            .declare(FONT_SELECTOR, SourceId(0), 0, vec![], vec![])
            .unwrap();
        builder
            .insert(
                FONT_SELECTOR,
                FontSelector {
                    cached: 87,
                    pending: [3, 5],
                },
                false,
            )
            .unwrap();
        let store = builder.finish().unwrap();
        // This authored PE has no font-selector code or populated font words.
        // Reading the old preferred positions cannot produce the retained data.
        let bytes = openmt2001::process_runtime::synthetic_loader();
        let pe = PeImage::with_game_data(&bytes, &store).unwrap();
        let mut selector = selector_birth(&pe).unwrap();
        assert_eq!(
            (selector.cached, selector.pending, selector.notify),
            (87, [3, 5], 0)
        );
        assert!(selector.source_available);
        selector.cached = 23;
        assert_eq!(selector.cached, 23);
        assert_eq!(store.get(FONT_SELECTOR).unwrap().cached, 87);
    }

    #[test]
    fn unavailable_font_birth_has_one_notice_and_no_source_fallback() {
        for reason in [Absence::Missing, Absence::Ambiguous, Absence::Malformed] {
            let mut builder = StoreBuilder::new(Default::default());
            builder
                .declare(
                    FONT_SELECTOR,
                    SourceId(0),
                    0,
                    vec![Requirement::Optional("Font selector")],
                    vec![],
                )
                .unwrap();
            builder.unavailable(FONT_SELECTOR, reason).unwrap();
            let store = builder.finish().unwrap();
            let bytes = openmt2001::process_runtime::synthetic_loader();
            let pe = PeImage::with_game_data(&bytes, &store).unwrap();
            for _ in 0..3 {
                let selector = selector_birth(&pe).unwrap();
                assert!(!selector.source_available);
                let mut fonts = super::super::case_zero_text::fixtures::fonts();
                fonts.selector = selector;
                // Poison every unavailable word. Neither the cache hit nor
                // pending-batch guard may observe those placeholder bytes.
                fonts.selector.cached = 93;
                fonts.selector.pending = [13, 23];
                fonts.current = u32::MAX;
                fonts.select(0).unwrap();
                assert_eq!(fonts.current, 0);
                assert!(fonts.select(93).is_err());
                fonts.current = u32::MAX;
                fonts.select455420_retained(0).unwrap();
                assert_eq!(fonts.current, 0);
                assert_eq!(fonts.selector.cached, 93);
                assert_eq!(store.get(FONT_SELECTOR).unwrap_err().reason, reason);
            }
            assert_eq!(store.capabilities().notices().len(), 1);
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
impl UiTextResources {
    pub fn invented(fonts: Fonts) -> Self {
        Self {
            construction_identity: super::ResourceIdentity::new(),
            manager: Box::new(fonts),
            literals: Literals {
                version: b"invented".to_vec(),
                space: b" ".to_vec(),
                colors: [0; 4],
            },
            tables: Vec::new(),
            pages: FontPages {
                name: "invented".into(),
                archive_range: 0..0,
                bytes: Vec::new(),
                records: Vec::new(),
            },
            language_stem: PathBuf::from("invented"),
            native_language_stem: b"invented".to_vec(),
            board_stem: None,
            board_format: None,
        }
    }
}
