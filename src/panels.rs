//! Original Font Group And Panels registration,004bd550.
//! Paths come from named source data; textures remain borrowed archive data.
//! This reconstructs registration without executing the original loader.

use crate::texture::TextureRecord;
use crate::{archive::ArchiveIndex, mesh::CachedMesh, pe::PeImage, texture::TextureSet};
use core::ops::Range;

pub struct FontPanels<'a> {
    /// Registration order before004df1f0 sorts by group and image area.
    pub textures: Vec<TextureRecord<'a>>,
    pub billboards: Range<usize>,
    /// Prefix-cache keys retained for subsequent original startup registration.
    pub cache_keys: Vec<String>,
}

impl<'a> FontPanels<'a> {
    pub fn from_v14(
        image: &PeImage<'_>,
        index: &ArchiveIndex,
        archive: &'a [u8],
        display_width: u32,
    ) -> Result<Self, String> {
        Self::from_v14_recording(image, index, archive, display_width, None)
    }

    pub(crate) fn from_v14_recording(
        image: &PeImage<'_>,
        index: &ArchiveIndex,
        archive: &'a [u8],
        display_width: u32,
        mut ranges: Option<&mut Vec<(usize, usize)>>,
    ) -> Result<Self, String> {
        let lookup = index.lookup();
        let mut payload = |path: &str| -> Result<&'a [u8], String> {
            let entry = lookup
                .find(path)
                .ok_or_else(|| format!("missing panel resource {path}"))?;
            let end = entry
                .offset
                .checked_add(entry.length)
                .ok_or("panel range overflow")?;
            if end > archive.len() as u64 {
                return Err("panel resource outside archive".into());
            }
            let start = entry.offset as usize;
            let end = end as usize;
            if let Some(ranges) = ranges.as_deref_mut() {
                ranges.push((start, end));
            }
            Ok(&archive[start..end])
        };
        let data = image.game_data()?;
        let fonts = data
            .get(crate::game_data::process::FONT_PATHS)
            .map_err(|error| error.to_string())?;
        let resources = data
            .get(crate::game_data::panels::PANEL_RESOURCES)
            .map_err(|error| error.to_string())?;
        let font = match display_width {
            640 | 1280 => 0,
            800 | 1600 => 1,
            _ => 2,
        };
        let font_path = core::str::from_utf8(&fonts.collections[font])
            .map_err(|_| "invalid font collection path")?;
        // Mode-1 font preloads do not register textures. The chosen font,
        // cursors and billboards register every record with dedicated flag0.
        // Font collections share the named source with the text manager.
        let mut textures = TextureSet::parse(payload(font_path)?)
            .map_err(|e| e.to_string())?
            .textures;
        textures.extend(
            TextureSet::parse(payload(&resources.cursor)?)
                .map_err(|e| e.to_string())?
                .textures,
        );
        let start = textures.len();
        textures.extend(
            TextureSet::parse(payload(&resources.billboards)?)
                .map_err(|e| e.to_string())?
                .textures,
        );
        let billboards = start..textures.len();

        // Ordered path operands of the source registration calls. Repeated
        // meshes are intentional. Parse their actual name tables so cache
        // registration follows original inputs rather than a flattened list.
        let mut keys: Vec<&str> = Vec::new();
        for path in &resources.meshes {
            let mesh = CachedMesh::parse(payload(path)?)?;
            for name in mesh.texture_names {
                //004ffad0 strips through the final backslash for non-GTD
                //textures;004fe510 compares only the query length, ASCII-folded.
                //Every original panel reference here takes the TT branch.
                if name.to_ascii_lowercase().contains(".gtd") {
                    return Err("panel GTD cache references are not implemented".into());
                }
                let key = name.rsplit('\\').next().unwrap();
                if keys.iter().any(|seen| {
                    seen.as_bytes()
                        .get(..key.len())
                        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(key.as_bytes()))
                }) {
                    continue;
                }
                let mut set = TextureSet::parse(payload(key)?).map_err(|e| e.to_string())?;
                if set.textures.len() != 1 || set.textures[0].header[0] & 2 != 0 {
                    return Err("panel texture needs unsupported dedicated registration".into());
                }
                textures.push(set.textures.remove(0));
                keys.push(key);
            }
        }
        Ok(Self {
            textures,
            billboards,
            cache_keys: keys.into_iter().map(str::to_owned).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires original panel atlas observations, archive and v1.4 executable"]
    fn matches_native_panel_atlas_forced_miss_fixture() {
        let read = |name| std::fs::read(crate::fixtures::path(name)).unwrap();
        let executable = read("OPENMT2001_EXE");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index =
            ArchiveIndex::parse(&read("OPENMT2001_ARCHIVE_DIR"), archive.len() as u64).unwrap();
        let panels = FontPanels::from_v14(
            &PeImage::parse(&executable).unwrap(),
            &index,
            &archive,
            1280,
        )
        .unwrap();
        let bytes = read("OPENMT2001_NATIVE_PANEL_ATLAS");
        let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!(&bytes[..8], b"MTPANEL2");
        assert_eq!((word(8), word(16)), (45, 0x027f));
        assert_eq!(panels.textures.len(), 45);
        assert_eq!(panels.billboards, 20..29);
        let inputs: Vec<_> = panels
            .textures
            .iter()
            .map(|t| crate::atlas::Input {
                width: t.width,
                height: t.height,
                group: 0,
                padding: 1,
            })
            .collect();
        let mut layout = crate::atlas::Layout::default();
        let regions = layout.pack(&inputs).unwrap();
        assert_eq!(layout.page_count(), word(12) as usize);
        let mut pages = vec![vec![0; 256 * 256 * 4]; layout.page_count()];
        let mut page_flags = vec![0; layout.page_count()];
        let mut at = 20;
        let mut normalized = Vec::new();
        let mut expected_uv = Vec::new();
        for (i, raw) in panels.textures.iter().enumerate() {
            // #712: native_panel_atlas.py explicitly calls 0x4ff2f0/0x4ff7a0
            // for every input, bypassing the cache-hit branch. Keep this
            // forced-miss atlas oracle; it is not an archive upload oracle.
            let flags = crate::texture::loader_flags(raw);
            assert_eq!(
                (flags, raw.width, raw.height),
                (word(at), word(at + 4), word(at + 8)),
                "source metadata {i}"
            );
            assert_eq!(
                regions[i],
                crate::atlas::Region {
                    page: word(at + 12) as usize,
                    origin: [word(at + 16), word(at + 20)]
                },
                "region {i}"
            );
            expected_uv.push(std::array::from_fn::<_, 4, _>(|j| word(at + 24 + j * 4)));
            at += 40;
            let pixels = crate::texture::loader_pixels(raw);
            assert_eq!(pixels, &bytes[at..at + pixels.len()], "loaded pixels {i}");
            at += pixels.len();
            normalized.push(pixels);
        }
        for i in crate::atlas::Layout::packing_order(&inputs) {
            let mut record = panels.textures[i].clone();
            record.header[0] = crate::texture::loader_flags(&record);
            record.texels = &normalized[i];
            let region = regions[i];
            page_flags[region.page] |= record.header[0] & 0xd000;
            let uv = crate::texture::write_atlas_region(
                &record,
                &mut pages[region.page],
                256,
                region.origin,
                1,
            )
            .unwrap();
            assert_eq!(uv.map(f32::to_bits), expected_uv[i], "normalized UV {i}");
        }
        for (i, page) in pages.iter().enumerate() {
            assert_eq!(
                (page_flags[i], 0),
                (word(at), word(at + 4)),
                "page flags/group {i}"
            );
            let levels = crate::texture::page_mipmaps(256, 256, page).unwrap();
            assert_eq!(levels.len() + 1, word(at + 8) as usize);
            at += 12;
            for (level, pixels) in std::iter::once(page).chain(&levels).enumerate() {
                assert_eq!(
                    pixels
                        .iter()
                        .zip(&bytes[at..at + pixels.len()])
                        .position(|(a, b)| a != b),
                    None,
                    "page {i} mip {level}"
                );
                at += pixels.len();
            }
        }
        assert_eq!(at, bytes.len());
    }
}
