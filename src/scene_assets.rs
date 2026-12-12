//! Original startup registration needed to resolve literal fallback handle240.
//! This does not infer a texture from its appearance or substitute a placeholder.
use crate::{
    archive::ArchiveIndex,
    game_data::presentation::{FACADE_FALLBACK, STARTUP_SCENE},
    mesh::CachedMesh,
    panels::FontPanels,
    pe::PeImage,
    texture::TextureSet,
};

/// Index in BuildTextures for the missing-slot handle used by488050.
/// Its five fallback facade entries all use this same index, without offsets.
/// A copy without the startup names or the handle uses the first facade.
pub fn initial_facade_fallback(
    image: &PeImage<'_>,
    index: &ArchiveIndex,
    archive: &[u8],
    display_width: u32,
) -> Result<usize, String> {
    initial_facade_fallback_recording(image, index, archive, display_width, None)
}

pub(crate) fn initial_facade_fallback_recording(
    image: &PeImage<'_>,
    index: &ArchiveIndex,
    archive: &[u8],
    display_width: u32,
    mut ranges: Option<&mut Vec<(usize, usize)>>,
) -> Result<usize, String> {
    let data = image.game_data()?;
    let (Ok(scene), Ok(fallback)) = (data.get(STARTUP_SCENE), data.get(FACADE_FALLBACK)) else {
        return Ok(0);
    };
    let panels = FontPanels::from_v14_recording(
        image,
        index,
        archive,
        display_width,
        ranges.as_deref_mut(),
    )?;
    let mut count = panels.textures.len();
    let mut keys = panels.cache_keys;
    let lookup = index.lookup();
    let mut payload = |path: &str| -> Result<&[u8], String> {
        let e = lookup
            .find(path)
            .ok_or_else(|| format!("missing startup resource {path}"))?;
        let start = e.offset as usize;
        let end = (e.offset + e.length) as usize;
        let slice = archive
            .get(start..end)
            .ok_or_else(|| "startup resource exceeds archive".to_string())?;
        if let Some(ranges) = ranges.as_deref_mut() {
            ranges.push((start, end));
        }
        Ok(slice)
    };
    // Four auction sources at4bce24..4bce63 followed by thirty player models
    // at4bd333..4bd53b.4bcdef loads FontPanels before these calls.
    for path in scene.furniture.iter().chain(&scene.players) {
        let mesh = CachedMesh::parse(payload(path)?)?;
        for name in mesh.texture_names {
            let key = name.rsplit('\\').next().unwrap();
            if keys.iter().any(|seen| {
                seen.as_bytes()
                    .get(..key.len())
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case(key.as_bytes()))
            }) {
                continue;
            }
            // The original dog track contains this non-file material reference.
            //4ffb56..65 returns0 after failed source lookup; no registration.
            if key.eq_ignore_ascii_case("standing_poses_phong3") && lookup.find(key).is_none() {
                continue;
            }
            let textures = TextureSet::parse(payload(key)?).map_err(|e| e.to_string())?;
            if textures.textures.len() != 1 || key.to_ascii_lowercase().contains(".gtd") {
                return Err("unsupported startup mesh texture reference".into());
            }
            count += 1;
            keys.push(key.to_owned());
        }
    }
    //4c10f0 registers BuildingTextures, then WaterTextures, then BuildTextures.
    let [building, water, facades] = &scene.collections;
    for path in [building, water] {
        count += TextureSet::parse(payload(path)?)
            .map_err(|e| e.to_string())?
            .textures
            .len();
    }
    let selected = (fallback.handle as usize)
        .checked_sub(count)
        .ok_or("fallback predates facade registry")?;
    let facades = TextureSet::parse(payload(facades)?).map_err(|e| e.to_string())?;
    if selected >= facades.textures.len() {
        return Err("fallback exceeds facade registry".into());
    }
    Ok(selected)
}

/// Original registered source retained for the four groups containing shared
/// textures referenced by the static city scene. Cache lookup still visits all
/// preceding startup model calls, including models not rendered by this scene.
pub struct SceneryTexture<'a> {
    pub name: Option<String>,
    pub texture: crate::texture::TextureRecord<'a>,
    pub group: i32,
    pub padding: u8,
    pub dedicated: bool,
}

pub struct SceneryPage {
    pub side: u32,
    pub flags: u32,
    pub group: i32,
    pub rgba: Vec<u8>,
}

pub struct SceneryRegion {
    pub page: usize,
    pub uv: [f32; 4],
}

/// Original004ea510 rewrites indexed UVs from an unchanged source copy.
/// A later part may overwrite a vertex shared with an earlier material.
pub fn scenery_mesh_uvs(
    mesh: &CachedMesh<'_>,
    rectangles: &[[f32; 4]],
) -> Result<Vec<[f32; 2]>, String> {
    if rectangles.len() != mesh.texture_names.len() {
        return Err("scenery texture rectangle count differs from mesh".into());
    }
    let source = mesh.uvs();
    let mut result = source.clone();
    for part in &mesh.parts {
        let rectangle = rectangles
            .get(usize::from(part.texture))
            .ok_or("scenery material outside rectangle table")?;
        for i in part.vertex_indices() {
            result[i] = std::array::from_fn(|axis| {
                (f64::from(source[i][axis]) * f64::from(rectangle[axis])
                    + f64::from(rectangle[axis + 2])) as f32
            });
        }
    }
    Ok(result)
}

/// Mixed original004df1f0 page order. Dedicated pages are closed slots;
/// shared placement uses the existing256-page algorithm without treating
/// dedicated image dimensions as free space for later images.
/// Original archive cache-hit pages: source pixels and flags are already
/// processed. This explicit path must not be used for uncached source images.
pub fn cached_scenery_pages(
    records: &[SceneryTexture<'_>],
) -> Result<(Vec<SceneryPage>, Vec<SceneryRegion>), String> {
    scenery_pages_with_material_loader(records, |record| {
        (std::borrow::Cow::Borrowed(record.texels), record.header[0])
    })
}

pub fn scenery_pages(
    records: &[SceneryTexture<'_>],
) -> Result<(Vec<SceneryPage>, Vec<SceneryRegion>), String> {
    // #712: all world registration inputs are archived TT/GTD records.
    cached_scenery_pages(records)
}

pub(crate) fn scenery_pages_with_material_loader<'a>(
    records: &[SceneryTexture<'a>],
    mut material: impl FnMut(&crate::texture::TextureRecord<'a>) -> (std::borrow::Cow<'a, [u8]>, u32),
) -> Result<(Vec<SceneryPage>, Vec<SceneryRegion>), String> {
    let inputs: Vec<_> = records
        .iter()
        .map(|record| crate::atlas::Input {
            width: record.texture.width,
            height: record.texture.height,
            group: record.group,
            padding: record.padding,
        })
        .collect();
    let mut pages: Vec<SceneryPage> = Vec::new();
    let mut shared_pages = Vec::new();
    let mut layout = crate::atlas::Layout::default();
    let mut regions: Vec<_> = records
        .iter()
        .map(|_| SceneryRegion {
            page: 0,
            uv: [0.; 4],
        })
        .collect();
    for i in crate::atlas::Layout::packing_order(&inputs) {
        let record = &records[i];
        let (page, origin) = if record.dedicated {
            let side = record.texture.width.max(record.texture.height);
            if !side.is_power_of_two() || side > 256 {
                return Err("unsupported dedicated scenery page size".into());
            }
            let index = pages.len();
            pages.push(SceneryPage {
                side,
                flags: 0,
                //004de8b0 closes this page without assigning shared-group+d440.
                group: 0,
                rgba: vec![0; side as usize * side as usize * 4],
            });
            (index, [0, 0])
        } else {
            let region = layout.place(inputs[i])?;
            if region.page == shared_pages.len() {
                shared_pages.push(pages.len());
                pages.push(SceneryPage {
                    side: 256,
                    flags: 0,
                    group: record.group,
                    rgba: vec![0; 256 * 256 * 4],
                });
            }
            (shared_pages[region.page], region.origin)
        };
        let (pixels, flags) = material(&record.texture);
        let mut loaded = record.texture.clone();
        loaded.header[0] = flags;
        loaded.texels = &pixels;
        let target = &mut pages[page];
        target.flags |= loaded.header[0] & 0xd000;
        let uv = crate::texture::write_atlas_region(
            &loaded,
            &mut target.rgba,
            target.side,
            origin,
            record.padding,
        )?;
        regions[i] = SceneryRegion { page, uv };
    }
    Ok((pages, regions))
}

/// Original group-12 registration used by the landlord corner medallions.
/// Keep its dedicated-page and two-pixel padding rules shared with local tools.
pub fn landlord_medallion_pages(
    set: &TextureSet<'_>,
) -> Result<(Vec<SceneryPage>, Vec<SceneryRegion>), String> {
    let records: Vec<_> = set
        .textures
        .iter()
        .map(|texture| SceneryTexture {
            name: None,
            texture: texture.clone(),
            group: 12,
            padding: 2,
            dedicated: texture.header[0] & 2 != 0,
        })
        .collect();
    scenery_pages(&records)
}

pub fn scenery_textures<'a>(
    image: &PeImage<'_>,
    index: &ArchiveIndex,
    archive: &'a [u8],
    display_width: u32,
) -> Result<Vec<SceneryTexture<'a>>, String> {
    startup_textures(image, index, archive, display_width, &[1, 6, 12], None)
}

/// Static city details reuse group-11 industrial textures and group-9 world
/// city textures: the lighthouse shares generic_ban2.tt with the crane base
/// registered at 4bdb1b. Retain the original groups and atlas layout.
pub fn static_detail_textures<'a>(
    image: &PeImage<'_>,
    index: &ArchiveIndex,
    archive: &'a [u8],
    display_width: u32,
) -> Result<Vec<SceneryTexture<'a>>, String> {
    startup_textures(
        image,
        index,
        archive,
        display_width,
        &[1, 6, 9, 11, 12],
        None,
    )
}

#[cfg(feature = "graphics")]
pub(crate) fn static_detail_textures_recording<'a>(
    image: &PeImage<'_>,
    index: &ArchiveIndex,
    archive: &'a [u8],
    display_width: u32,
    ranges: &mut Vec<(usize, usize)>,
) -> Result<Vec<SceneryTexture<'a>>, String> {
    startup_textures(
        image,
        index,
        archive,
        display_width,
        &[1, 6, 9, 11, 12],
        Some(ranges),
    )
}

/// Original complete resident texture group3, plus the panel cache prefix.
pub fn people_textures<'a>(
    image: &PeImage<'_>,
    index: &ArchiveIndex,
    archive: &'a [u8],
    display_width: u32,
) -> Result<Vec<SceneryTexture<'a>>, String> {
    startup_textures(image, index, archive, display_width, &[3], None)
}

/// Original road-model registration uses startup texture group 4.
pub fn vehicle_textures<'a>(
    image: &PeImage<'_>,
    index: &ArchiveIndex,
    archive: &'a [u8],
    display_width: u32,
) -> Result<Vec<SceneryTexture<'a>>, String> {
    startup_textures(image, index, archive, display_width, &[4], None)
}

/// Transport meshes register in group 10 but reuse earlier cached texture keys
/// from road, scenery and actor groups 4, 6 and 9.
pub fn transport_textures<'a>(
    image: &PeImage<'_>,
    index: &ArchiveIndex,
    archive: &'a [u8],
    display_width: u32,
) -> Result<Vec<SceneryTexture<'a>>, String> {
    startup_textures(image, index, archive, display_width, &[4, 6, 9, 10], None)
}

/// Original auction room group1 and player-character group2, in startup order.
pub fn auction_textures<'a>(
    image: &PeImage<'_>,
    index: &ArchiveIndex,
    archive: &'a [u8],
    display_width: u32,
) -> Result<Vec<SceneryTexture<'a>>, String> {
    startup_textures(image, index, archive, display_width, &[1, 2], None)
}

/// Result actors reuse the player group and Mr Monopoly from original group9.
pub fn result_textures<'a>(
    image: &PeImage<'_>,
    index: &ArchiveIndex,
    archive: &'a [u8],
    display_width: u32,
) -> Result<Vec<SceneryTexture<'a>>, String> {
    startup_textures(image, index, archive, display_width, &[1, 2, 9], None)
}

/// Original tutor meshes are registered in startup group 8 at 4bd04e.
pub fn tutor_textures<'a>(
    image: &PeImage<'_>,
    index: &ArchiveIndex,
    archive: &'a [u8],
    display_width: u32,
) -> Result<Vec<SceneryTexture<'a>>, String> {
    startup_textures(image, index, archive, display_width, &[8], None)
}

// Original cache hits compare only the query-length ASCII-folded prefix.
// The first lexicographic key at or above the query is sufficient to decide
// whether any registered name starts with it; registration order stays intact.
fn registered_texture_name(keys: &std::collections::BTreeSet<String>, query: &str) -> bool {
    let folded = query.to_ascii_lowercase();
    keys.range::<str, _>((
        std::ops::Bound::Included(folded.as_str()),
        std::ops::Bound::Unbounded,
    ))
    .next()
    .is_some_and(|key| key.starts_with(folded.as_str()))
}

fn startup_textures<'a>(
    image: &PeImage<'_>,
    index: &ArchiveIndex,
    archive: &'a [u8],
    display_width: u32,
    groups: &[i32],
    mut ranges: Option<&mut Vec<(usize, usize)>>,
) -> Result<Vec<SceneryTexture<'a>>, String> {
    let panels = FontPanels::from_v14_recording(
        image,
        index,
        archive,
        display_width,
        ranges.as_deref_mut(),
    )?;
    let lookup = index.lookup();
    if let Some(ranges) = ranges.as_deref_mut() {
        for optional in [
            crate::city_light_locators::PATH,
            crate::city_light_locators::LANDING_PATH,
        ] {
            if let Some(entry) = lookup.find(optional) {
                let start = entry.offset as usize;
                let end = (entry.offset + entry.length) as usize;
                if end <= archive.len() {
                    ranges.push((start, end));
                }
            }
        }
    }
    let keys = panels.cache_keys;
    let mut registered_names: std::collections::BTreeSet<_> =
        keys.iter().map(|key| key.to_ascii_lowercase()).collect();
    let panel_collection_count = panels.billboards.end;
    let mut result: Vec<_> = panels
        .textures
        .into_iter()
        .enumerate()
        .map(|(i, texture)| SceneryTexture {
            name: i
                .checked_sub(panel_collection_count)
                .map(|i| keys[i].clone()),
            texture,
            group: 0,
            padding: 1,
            dedicated: false,
        })
        .collect();
    let mut transport_refs: Option<crate::executable::model_references::TransportModelReferences> =
        None;
    for &(group, padding, paths) in SCENERY_STARTUP_MESHES {
        let names = paths.names(image, &mut transport_refs)?;
        for path in names {
            if crate::city_light_locators::skip_unavailable_startup_mesh(&path, index, archive) {
                continue;
            }
            let Some(entry) = lookup.find(&path) else {
                let feature = match paths {
                    StartupPaths::AmbientAlias(_) => {
                        crate::content_notice::Feature::TransportModels
                    }
                    _ => match group {
                        3 => crate::content_notice::Feature::PeopleModels,
                        4 => crate::content_notice::Feature::RoadModels,
                        9 | 10 => crate::content_notice::Feature::TransportModels,
                        _ => return Err(format!("missing startup mesh {path}")),
                    },
                };
                crate::content_notice::once(
                    feature,
                    "Named model appearance unavailable; check source assets.",
                );
                continue;
            };
            let start = entry.offset as usize;
            let end = (entry.offset + entry.length) as usize;
            let data = archive
                .get(start..end)
                .ok_or("startup mesh outside archive")?;
            if let Some(ranges) = ranges.as_deref_mut() {
                ranges.push((start, end));
            }
            let mesh = CachedMesh::parse(data)?;
            for name in mesh.texture_names {
                let key = name.rsplit('\\').next().unwrap();
                if registered_texture_name(&registered_names, key) {
                    continue;
                }
                if key.to_ascii_lowercase().contains(".gtd") {
                    return Err("unsupported scenery GTD model reference".into());
                }
                let Some(entry) = lookup.find(key) else {
                    // Original004ffb56..65 returns0 without registration.
                    if key.eq_ignore_ascii_case("standing_poses_phong3")
                        || key.eq_ignore_ascii_case("maya_models_white4by4.tt")
                    {
                        continue;
                    }
                    return Err(format!("missing startup texture {key}"));
                };
                let start = entry.offset as usize;
                let end = (entry.offset + entry.length) as usize;
                let data = archive
                    .get(start..end)
                    .ok_or("startup texture outside archive")?;
                if let Some(ranges) = ranges.as_deref_mut() {
                    ranges.push((start, end));
                }
                let mut set = TextureSet::parse(data).map_err(|e| e.to_string())?;
                if set.textures.len() != 1 {
                    return Err("unsupported scenery texture collection".into());
                }
                let texture = set.textures.remove(0);
                registered_names.insert(key.to_ascii_lowercase());
                if groups.contains(&group) {
                    result.push(SceneryTexture {
                        name: Some(key.to_owned()),
                        dedicated: texture.header[0] & 2 != 0,
                        texture,
                        group,
                        padding,
                    });
                }
            }
        }
    }
    // Original004fed60 copies cache user-data at packed directory record+0x112.
    // Original004ffdcb..004ffdda merges only bit2 before004ffde0 selects a page.
    for record in &mut result {
        if let Some(name) = &record.name {
            let entry = lookup.find(name).ok_or("missing scenery cache metadata")?;
            let cache_flags = (entry.metadata[4] >> 16) | (entry.metadata[5] << 16);
            record.texture.header[0] |= cache_flags & 2;
            record.dedicated = record.texture.header[0] & 2 != 0;
        }
    }
    Ok(result)
}

// Ordered004fff00 registrations after FontPanels in004bcda0's startup caller.
// Entries retain original group and registration byte32 (padding). Repeated
// model calls are intentional; cache hits are resolved from original names.
// GTD-only registrations do not add TT cache keys. All TT registrations in
// groups1/6/12 are retained, including dedicated pages affecting packing order.
#[derive(Clone, Copy)]
enum StartupPaths {
    Furniture,
    Players,
    /// Rows of the street detail registration.
    Details(usize, usize),
    Map,
    Landscape,
    Tutor,
    Industrial,
    Buildings,
    TreeTrunk,
    Roofs,
    People,
    Road,
    Ambient,
    Transport,
    AmbientAlias(usize),
}
impl StartupPaths {
    /// Names from the startup scene item; empty when a copy does not supply it.
    fn scene_names(self, image: &PeImage<'_>) -> Result<Option<Vec<String>>, String> {
        let data = image.game_data()?;
        let Ok(scene) = data.get(STARTUP_SCENE) else {
            return Ok(Some(Vec::new()));
        };
        Ok(Some(match self {
            Self::Furniture => scene.furniture.to_vec(),
            Self::Players => scene.players.to_vec(),
            Self::Details(from, to) => scene.details[from..to].to_vec(),
            Self::Map => vec![scene.map.clone()],
            Self::Landscape => scene.landscape.to_vec(),
            Self::Tutor => scene.tutor.to_vec(),
            Self::Industrial => scene.industrial.to_vec(),
            Self::Buildings => scene.buildings.clone(),
            Self::TreeTrunk => vec![scene.tree_trunk.clone()],
            _ => return Ok(None),
        }))
    }
    fn names(
        self,
        image: &PeImage<'_>,
        transport_refs: &mut Option<crate::executable::model_references::TransportModelReferences>,
    ) -> Result<Vec<String>, String> {
        use crate::executable::model_references::{
            PeopleModelReferences, RoadModelReferences, TransportModelReferences,
        };
        fn get_transport<'a>(
            slot: &'a mut Option<TransportModelReferences>,
            image: &PeImage<'_>,
        ) -> Result<&'a TransportModelReferences, String> {
            if slot.is_none() {
                *slot = Some(TransportModelReferences::extract(image.raw())?);
            }
            Ok(slot.as_ref().unwrap())
        }
        let named = match self {
            StartupPaths::Roofs => {
                return Ok(image
                    .game_data()?
                    .get(crate::game_data::presentation::ROOF_MODELS)
                    .map(|models| models.paths.to_vec())
                    .unwrap_or_default());
            }
            StartupPaths::People => {
                let r = PeopleModelReferences::extract(image.raw())?;
                Some(
                    r.bodies
                        .into_iter()
                        .flatten()
                        .chain(r.bags)
                        .collect::<Vec<_>>(),
                )
            }
            StartupPaths::Road => Some(
                RoadModelReferences::extract(image.raw())?
                    .texture_registration
                    .into(),
            ),
            StartupPaths::Ambient => {
                Some(get_transport(transport_refs, image)?.ambient.clone().into())
            }
            StartupPaths::Transport => Some(
                get_transport(transport_refs, image)?
                    .vehicles
                    .clone()
                    .into(),
            ),
            StartupPaths::AmbientAlias(row) => Some(vec![
                get_transport(transport_refs, image)?.ambient[row].clone(),
            ]),
            _ => return Ok(self.scene_names(image)?.unwrap_or_default()),
        };
        named.ok_or_else(|| "invalid model-reference family".into())
    }
}
const SCENERY_STARTUP_MESHES: &[(i32, u8, StartupPaths)] = &[
    (1, 2, StartupPaths::Furniture),
    (2, 2, StartupPaths::Players),
    (3, 2, StartupPaths::People),
    (4, 2, StartupPaths::Road),
    (6, 2, StartupPaths::Roofs),
    (6, 1, StartupPaths::Details(0, 18)),
    (6, 1, StartupPaths::AmbientAlias(3)),
    (6, 1, StartupPaths::Details(19, 24)),
    (6, 2, StartupPaths::Map),
    (6, 1, StartupPaths::Landscape),
    (8, 2, StartupPaths::Tutor),
    (9, 2, StartupPaths::Ambient),
    (10, 2, StartupPaths::Transport),
    (11, 2, StartupPaths::Industrial),
    (12, 2, StartupPaths::Buildings),
    (12, 1, StartupPaths::TreeTrunk),
];

#[cfg(test)]
mod tests {
    #[test]
    fn archived_world_material_preserves_stored_texels_and_flags() {
        // #712: 0x4ffb42/0x4ff8a7 skip saturation and alpha classification.
        let stored = [24, 56, 198, 128];
        for dedicated in [false, true] {
            let mut header = [0u32; 14];
            header[0] = 0x4000 | if dedicated { 2 } else { 0 };
            header[1] = 1;
            header[2] = 1;
            header[3] = 1f32.to_bits();
            header[4] = 1f32.to_bits();
            let mut payload = 1u32.to_le_bytes().to_vec();
            for word in header {
                payload.extend(word.to_le_bytes());
            }
            payload.extend(stored);
            let set = crate::texture::TextureSet::parse(&payload).unwrap();
            let texture = set.textures[0].clone();
            assert_ne!(crate::texture::loader_pixels(&texture), stored);
            assert_ne!(crate::texture::loader_flags(&texture), header[0]);
            let records = [super::SceneryTexture {
                name: Some("world.tt".into()),
                texture,
                group: 6,
                padding: 1,
                dedicated,
            }];
            let (pages, regions) = super::scenery_pages(&records).unwrap();
            assert_eq!((pages.len(), regions.len()), (1, 1));
            let page = &pages[regions[0].page];
            assert_eq!(page.flags, 0x4000);
            assert_eq!(page.side, if dedicated { 1 } else { 256 });
            assert_eq!(page.group, if dedicated { 0 } else { 6 });
            let [_, _, u, v] = regions[0].uv;
            let x = (u * page.side as f32) as usize;
            let y = (v * page.side as f32) as usize;
            let at = (y * page.side as usize + x) * 4;
            assert_eq!(&page.rgba[at..at + 4], stored);
            if !dedicated {
                assert_eq!(&page.rgba[at - 4..at], stored, "edge padding");
            }
        }
    }

    #[test]
    #[ignore = "requires supplied original archive and v1.4 executable"]
    fn original_scenery_materials_match_stored_archive_texels() {
        let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
        let exe = read("OPENMT2001_EXE");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index = crate::archive::ArchiveIndex::parse(
            &read("OPENMT2001_ARCHIVE_DIR"),
            archive.len() as u64,
        )
        .unwrap();
        let image = crate::pe::PeImage::parse(&exe).unwrap();
        let records = super::scenery_textures(&image, &index, &archive, 1280).unwrap();
        assert_eq!(records.len(), 246);
        assert_scenery_pages_match_stored_records(&records);
    }

    // Check submitted pixels directly against the archive records. Region UVs
    // locate each image; this does not repeat the atlas placement algorithm or
    // call the production pixel writer to construct the expected result.
    fn assert_scenery_pages_match_stored_records(records: &[super::SceneryTexture<'_>]) {
        let (pages, regions) = super::scenery_pages(records).unwrap();
        assert_eq!(regions.len(), records.len());
        let mut covered: Vec<_> = pages
            .iter()
            .map(|page| vec![false; (page.side * page.side) as usize])
            .collect();
        let mut flags = vec![0; pages.len()];
        for (record, region) in records.iter().zip(&regions) {
            let page = &pages[region.page];
            let texture = &record.texture;
            let side = page.side as usize;
            let width = texture.width as usize;
            let height = texture.height as usize;
            assert_eq!(page.rgba.len(), side * side * 4);
            assert_eq!(page.group, if record.dedicated { 0 } else { record.group });
            assert_eq!(
                region.uv[..2],
                [width as f32 / side as f32, height as f32 / side as f32]
            );
            let [x, y] = [region.uv[2], region.uv[3]].map(|uv| {
                let coordinate = uv * side as f32;
                assert_eq!(coordinate.fract(), 0.);
                coordinate as usize
            });
            let padding = usize::from(record.padding);
            // 004de460 repeats edge texels, including corners, except on an
            // axis that fills the page. Dedicated images suppress both borders.
            let border = |size| {
                if texture.header[0] & 2 == 0 && size + padding * 2 < side {
                    padding
                } else {
                    0
                }
            };
            let horizontal = border(width);
            let vertical = border(height);
            assert!(x >= horizontal && x + width + horizontal <= side);
            assert!(y >= vertical && y + height + vertical <= side);
            for row in y - vertical..y + height + vertical {
                for column in x - horizontal..x + width + horizontal {
                    let source_x = column.saturating_sub(x).min(width - 1);
                    let source_y = row.saturating_sub(y).min(height - 1);
                    let source = (source_y * width + source_x) * 4;
                    let pixel = row * side + column;
                    assert_eq!(
                        &page.rgba[pixel * 4..pixel * 4 + 4],
                        &texture.texels[source..source + 4],
                        "record {:?}, page {}, pixel ({column}, {row})",
                        record.name,
                        region.page,
                    );
                    covered[region.page][pixel] = true;
                }
            }
            flags[region.page] |= texture.header[0] & 0xd000;
        }
        for (i, page) in pages.iter().enumerate() {
            assert_eq!(page.flags, flags[i]);
            for (pixel, covered) in page
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .map(<[u8; 4]>::as_slice)
                .zip(&covered[i])
            {
                if !covered {
                    assert_eq!(pixel, [0; 4], "unused texels on page {i}");
                }
            }
        }
    }

    #[test]
    fn archived_scenery_regions_preserve_stored_texels_and_padding() {
        // Distinct texels expose row/column swaps and incorrect edge padding.
        // Include shared pages, separate groups, full-width images, the exact
        // padding cutoff, and rectangular dedicated pages with unused texels.
        let cases = [
            (4, 8, 6, 1, false),
            (8, 4, 6, 2, false),
            (256, 4, 6, 1, false),
            (254, 4, 6, 1, false),
            (4, 4, 12, 1, false),
            (8, 4, 12, 2, true),
        ];
        let pixels: Vec<Vec<u8>> = cases
            .iter()
            .enumerate()
            .map(|(i, &(width, height, ..))| {
                (0..width * height)
                    .flat_map(|pixel| [pixel as u8, (pixel / width) as u8, 198 + i as u8, 128])
                    .collect()
            })
            .collect();
        let records: Vec<_> = cases
            .iter()
            .zip(&pixels)
            .map(|(&(width, height, group, padding, dedicated), pixels)| {
                let mut header = [0; 14];
                header[0] = 0x4000 | if dedicated { 2 } else { 0 };
                super::SceneryTexture {
                    name: None,
                    texture: crate::texture::TextureRecord {
                        header,
                        width,
                        height,
                        texels: pixels,
                    },
                    group,
                    padding,
                    dedicated,
                }
            })
            .collect();
        assert_scenery_pages_match_stored_records(&records);
    }

    #[test]
    fn indexed_texture_prefixes_match_linear_registration() {
        let mut legacy = Vec::<String>::new();
        let mut indexed = std::collections::BTreeSet::new();
        let mut queries: Vec<String> = [
            "AlphaLong.tt",
            "alpha",
            "AlphaSuffix.tt",
            "ALPHALONG.TT",
            "foo12",
            "foo",
            "foo123",
            "foobar",
            "FOO12",
            "f",
            "f/",
            "a\\b",
            "a/b",
            "Ångström.tt",
            "ÅNGSTRöM.TT",
            "ångström.tt",
            "İmage",
            "image",
            "ß",
            "SS",
            "",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        for n in 0..256 {
            queries.extend([
                format!("Texture{n:04}Long.tt"),
                format!("TEXTURE{n:04}"),
                format!("texture{n:04}long.TT"),
                format!("texture{n:04}long.tt.extra"),
            ]);
        }
        for query in queries {
            let expected = legacy.iter().any(|seen| {
                seen.as_bytes()
                    .get(..query.len())
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case(query.as_bytes()))
            });
            assert_eq!(
                super::registered_texture_name(&indexed, &query),
                expected,
                "{query:?}"
            );
            if !expected {
                legacy.push(query.clone());
                indexed.insert(query.to_ascii_lowercase());
            }
        }
        assert!(super::registered_texture_name(&indexed, ""));
        assert!(!super::registered_texture_name(
            &std::collections::BTreeSet::new(),
            ""
        ));
    }

    #[test]
    #[ignore = "requires supplied original archive and v1.4 executable"]
    fn original_startup_texture_prefixes_match_linear_registration() {
        let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
        let exe = read("OPENMT2001_EXE");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index = crate::archive::ArchiveIndex::parse(
            &read("OPENMT2001_ARCHIVE_DIR"),
            archive.len() as u64,
        )
        .unwrap();
        let image = crate::pe::PeImage::parse(&exe).unwrap();
        let mut legacy = crate::panels::FontPanels::from_v14(&image, &index, &archive, 1280)
            .unwrap()
            .cache_keys;
        let mut indexed: std::collections::BTreeSet<_> =
            legacy.iter().map(|key| key.to_ascii_lowercase()).collect();
        let mut queries = 0;
        let mut transport_refs = None;
        for &(_, _, paths) in super::SCENERY_STARTUP_MESHES {
            for path in paths.names(&image, &mut transport_refs).unwrap() {
                let entry = index.find(&path).unwrap();
                let mesh = crate::mesh::CachedMesh::parse(
                    &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
                )
                .unwrap();
                for name in mesh.texture_names {
                    let key = name.rsplit('\\').next().unwrap();
                    let expected = legacy.iter().any(|seen| {
                        seen.as_bytes()
                            .get(..key.len())
                            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(key.as_bytes()))
                    });
                    assert_eq!(
                        super::registered_texture_name(&indexed, key),
                        expected,
                        "{key:?}"
                    );
                    if !expected && index.find(key).is_some() {
                        legacy.push(key.to_owned());
                        indexed.insert(key.to_ascii_lowercase());
                    }
                    queries += 1;
                }
            }
        }
        assert!(queries > 500);
        eprintln!(
            "Original startup prefix registry: {queries} query decisions matched the linear scan"
        );
    }

    #[test]
    #[ignore = "requires original scenery mesh UV observations and assets"]
    fn matches_native_scenery_mesh_uvs() {
        check_mesh_uvs(false, "OPENMT2001_NATIVE_SCENERY_MESH_UV", 57);
    }

    #[test]
    #[ignore = "requires original people atlas UV observations and assets"]
    fn matches_native_people_mesh_uvs() {
        check_mesh_uvs(true, "OPENMT2001_NATIVE_PEOPLE_UV", 64);
    }

    fn check_mesh_uvs(people: bool, fixture: &str, count: u32) {
        let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
        let exe = read("OPENMT2001_EXE");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index = crate::archive::ArchiveIndex::parse(
            &read("OPENMT2001_ARCHIVE_DIR"),
            archive.len() as u64,
        )
        .unwrap();
        let loader = if people {
            super::people_textures
        } else {
            super::scenery_textures
        };
        let records = loader(
            &crate::pe::PeImage::parse(&exe).unwrap(),
            &index,
            &archive,
            1280,
        )
        .unwrap();
        let (_, regions) = super::scenery_pages(&records).unwrap();
        let bytes = read(fixture);
        let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!(&bytes[..8], b"MTSCUV01");
        assert_eq!(word(8), count);
        let mut at = 12;
        for _ in 0..word(8) {
            let name_len = word(at) as usize;
            let count = word(at + 4) as usize;
            at += 8;
            let name = std::str::from_utf8(&bytes[at..at + name_len]).unwrap();
            at += name_len;
            let entry = index.find(name).unwrap();
            let mesh = crate::mesh::CachedMesh::parse(
                &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
            )
            .unwrap();
            let rectangles: Vec<_> = mesh
                .texture_names
                .iter()
                .map(|name| {
                    let key = name.rsplit('\\').next().unwrap();
                    records
                        .iter()
                        .position(|record| {
                            record.name.as_ref().is_some_and(|seen| {
                                seen.as_bytes().get(..key.len()).is_some_and(|prefix| {
                                    prefix.eq_ignore_ascii_case(key.as_bytes())
                                })
                            })
                        })
                        .map_or([1., 1., 0., 0.], |i| regions[i].uv)
                })
                .collect();
            let uvs = super::scenery_mesh_uvs(&mesh, &rectangles).unwrap();
            assert_eq!(uvs.len(), count);
            for uv in uvs {
                assert_eq!(uv.map(f32::to_bits), [word(at), word(at + 4)], "{name}");
                at += 8;
            }
        }
        assert_eq!(at, bytes.len());
    }

    #[test]
    #[ignore = "requires original complete scenery group observations and assets"]
    fn matches_native_scenery_forced_miss_registration() {
        check_registration(
            false,
            "OPENMT2001_NATIVE_SCENERY_GROUPS",
            [246, 171, 0x027f],
        );
    }

    #[test]
    #[ignore = "requires original complete people group observations and assets"]
    fn matches_native_people_forced_miss_registration() {
        check_registration(true, "OPENMT2001_NATIVE_PEOPLE_PAGES", [211, 14, 0x037f]);
    }

    fn check_registration(people: bool, fixture: &str, expected: [u32; 3]) {
        let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
        let exe = read("OPENMT2001_EXE");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index = crate::archive::ArchiveIndex::parse(
            &read("OPENMT2001_ARCHIVE_DIR"),
            archive.len() as u64,
        )
        .unwrap();
        let loader = if people {
            super::people_textures
        } else {
            super::scenery_textures
        };
        let records = loader(
            &crate::pe::PeImage::parse(&exe).unwrap(),
            &index,
            &archive,
            1280,
        )
        .unwrap();
        let bytes = read(fixture);
        let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!(&bytes[..8], b"MTSCGP01");
        assert_eq!([word(8), word(12), word(16)], expected);
        assert_eq!(records.len(), word(8) as usize);
        // #712: scenery_shared_group_probe.py explicitly runs 0x4ff2f0/
        // 0x4ff7a0 on every record. Retain its forced-miss layout/mip oracle
        // without treating its converted pixels as archive-hit expectations.
        let (pages, regions) = super::scenery_pages_with_material_loader(&records, |record| {
            (
                crate::texture::loader_pixels(record).into(),
                crate::texture::loader_flags(record),
            )
        })
        .unwrap();
        assert_eq!(pages.len(), word(12) as usize);
        let mut at = 20;
        for (record, region) in records.iter().zip(&regions) {
            let name_len = word(at) as usize;
            assert_eq!(u32::from(record.dedicated), word(at + 8));
            assert_eq!(record.group as u32, word(at + 12));
            assert_eq!(record.padding, bytes[at + 18]);
            at += 22;
            let name = std::str::from_utf8(&bytes[at..at + name_len]).unwrap();
            at += name_len;
            if let Some(actual_name) = &record.name {
                assert!(actual_name.eq_ignore_ascii_case(name));
            }
            assert_eq!(
                crate::texture::loader_flags(&record.texture),
                word(at),
                "{name}"
            );
            assert_eq!(
                (record.texture.width, record.texture.height),
                (word(at + 4), word(at + 8)),
                "{name}"
            );
            assert_eq!(region.page as u32, word(at + 12), "page for {name}");
            assert_eq!(
                region.uv.map(f32::to_bits),
                std::array::from_fn(|i| word(at + 24 + i * 4)),
                "UV for {name}"
            );
            at += 40;
            let pixels = crate::texture::loader_pixels(&record.texture);
            assert_eq!(pixels, bytes[at..at + pixels.len()], "{name}");
            at += pixels.len();
        }
        for (i, page) in pages.iter().enumerate() {
            assert_eq!(
                (page.flags, page.group as u32),
                (word(at), word(at + 4)),
                "page flags/group {i}"
            );
            assert_eq!((page.side, page.side), (word(at + 8), word(at + 12)));
            let mut levels = vec![page.rgba.clone()];
            levels.extend(crate::texture::page_mipmaps(page.side, page.side, &page.rgba).unwrap());
            assert_eq!(levels.len(), word(at + 16) as usize);
            at += 20;
            for level in levels {
                assert_eq!(level, bytes[at..at + level.len()], "page {i}");
                at += level.len();
            }
        }
        assert_eq!(at, bytes.len());
    }

    #[test]
    #[ignore = "requires original startup registration fixture, image and archive"]
    fn matches_native_fallback_handle() {
        let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
        let exe = read("OPENMT2001_EXE");
        let dir = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let native = read("OPENMT2001_NATIVE_STARTUP_REGISTRY");
        assert_eq!(&native[..8], b"MTREG240");
        let index = crate::archive::ArchiveIndex::parse(&dir, archive.len() as u64).unwrap();
        let image = crate::pe::PeImage::parse(&exe).unwrap();
        let actual = super::initial_facade_fallback(&image, &index, &archive, 1280).unwrap();
        assert_eq!(
            actual as u32,
            u32::from_le_bytes(native[8..12].try_into().unwrap())
        );
    }
}
