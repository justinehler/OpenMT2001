//! Optional ambient-light art shared by windowed and headless capability probes.
use crate::{
    archive::ArchiveIndex,
    executable::notice::{Report, State},
    mesh::CachedMesh,
};
pub const PATH: &str = "gamedata2/landing_lights/flashing_lights.tm";
pub fn read(index: &ArchiveIndex, archive: &[u8]) -> Result<[[f32; 3]; 2], String> {
    let entry = index
        .find(PATH)
        .ok_or("ambient-light locator model missing")?;
    let mesh = CachedMesh::parse(
        archive
            .get(entry.offset as usize..(entry.offset + entry.length) as usize)
            .ok_or("ambient-light locator range")?,
    )?;
    if mesh.vertex_count != 0 || mesh.frames != 1 || mesh.opaque_records_28.len() != 4 * 28 {
        return Err("invalid ambient-light locator topology".into());
    }
    let positions = std::array::from_fn(|i| {
        std::array::from_fn(|axis| {
            let at = i * 28 + axis * 4;
            f32::from_le_bytes(mesh.opaque_records_28[at..at + 4].try_into().unwrap())
        })
    });
    if positions.iter().flatten().any(|v| !v.is_finite()) {
        return Err("nonfinite ambient-light locator".into());
    }
    Ok(positions)
}
pub fn optional(index: &ArchiveIndex, archive: &[u8]) -> Option<[[f32; 3]; 2]> {
    let value = read(index, archive);
    let dependency = if value.is_ok() {
        "Flashing-light locator art"
    } else {
        "Flashing-light art unavailable; ambient lights disabled."
    };
    Report::current().optional(
        "Ambient lights",
        dependency,
        if index.find(PATH).is_some() {
            State::Malformed
        } else {
            State::Missing
        },
        value,
    )
}
/// The locator-only model adds no texture handles. Its absence must not
/// abort the shared startup texture-registration walk before the optional
/// light renderer has a chance to disable itself.
pub fn skip_unavailable_startup_mesh(path: &str, index: &ArchiveIndex, archive: &[u8]) -> bool {
    path.replace('\\', "/").eq_ignore_ascii_case(PATH) && optional(index, archive).is_none()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn absent_ambient_art_is_disabled_once_without_rejecting_the_file_set() {
        let report = Report::default();
        let _scope = report.enter();
        let index = ArchiveIndex {
            header_words: [0; 8],
            version: 0,
            header_flags: 0,
            entries: vec![],
        };
        for _ in 0..3 {
            assert!(optional(&index, &[]).is_none());
        }
        assert!(skip_unavailable_startup_mesh(PATH, &index, &[]));
        assert!(skip_unavailable_startup_mesh(
            &PATH.replace('/', "\\"),
            &index,
            &[]
        ));
        assert!(!skip_unavailable_startup_mesh(
            "required-city-model.tm",
            &index,
            &[]
        ));
        let rows = report.snapshot();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].state, State::Missing);
    }
}
